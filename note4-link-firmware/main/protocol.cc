#include "protocol.h"

#include <cstring>

#include "esp_rom_crc.h"
#include "rom/miniz.h"

namespace note4link {

namespace {

inline uint16_t ReadLe16(const uint8_t* p) {
    return static_cast<uint16_t>(p[0]) | (static_cast<uint16_t>(p[1]) << 8);
}

inline uint32_t ReadLe32(const uint8_t* p) {
    return static_cast<uint32_t>(p[0]) |
           (static_cast<uint32_t>(p[1]) << 8) |
           (static_cast<uint32_t>(p[2]) << 16) |
           (static_cast<uint32_t>(p[3]) << 24);
}

}  // namespace

uint16_t ComputeCrc16Ccitt(const uint8_t* data, size_t len) {
    uint16_t crc = 0xFFFF;
    for (size_t i = 0; i < len; ++i) {
        crc ^= static_cast<uint16_t>(data[i]) << 8;
        for (int b = 0; b < 8; ++b) {
            if (crc & 0x8000) {
                crc = static_cast<uint16_t>((crc << 1) ^ 0x1021);
            } else {
                crc = static_cast<uint16_t>(crc << 1);
            }
        }
    }
    return crc;
}

uint32_t ComputeCrc32(const uint8_t* data, size_t len) {
    return esp_rom_crc32_le(0, data, static_cast<uint32_t>(len));
}

std::vector<uint8_t> EncodePacket(MsgType type, uint8_t seq,
                                  const uint8_t* payload, size_t len,
                                  uint8_t flags) {
    std::vector<uint8_t> out;
    out.reserve(kHeaderSize + len + kCrcSize);
    out.push_back(kMagic0);
    out.push_back(kMagic1);
    out.push_back(static_cast<uint8_t>(((kProtocolVersion & 0x0F) << 4) | (flags & 0x0F)));
    out.push_back(static_cast<uint8_t>(type));
    out.push_back(seq);
    out.push_back(static_cast<uint8_t>(len & 0xFF));
    out.push_back(static_cast<uint8_t>((len >> 8) & 0xFF));
    if (len > 0 && payload != nullptr) {
        out.insert(out.end(), payload, payload + len);
    }
    // CRC16 covers bytes [2 .. end] (version_flags through payload)
    const uint16_t crc = ComputeCrc16Ccitt(out.data() + 2, out.size() - 2);
    out.push_back(static_cast<uint8_t>(crc & 0xFF));
    out.push_back(static_cast<uint8_t>((crc >> 8) & 0xFF));
    return out;
}

bool ParseFrameBegin(const uint8_t* data, size_t len, FrameBeginHeader* out) {
    // 25 bytes fixed header:
    // frame_id(2), width(2), height(2), bpp(1), compression(1), refresh_mode(1),
    // rect_x(2), rect_y(2), rect_w(2), rect_h(2), total_bytes(4), crc32(4)
    if (len < 25 || out == nullptr) {
        return false;
    }
    out->frame_id = ReadLe16(data + 0);
    out->width = ReadLe16(data + 2);
    out->height = ReadLe16(data + 4);
    out->bpp = data[6];
    out->compression = data[7];
    out->refresh_mode = data[8];
    out->rect_x = ReadLe16(data + 9);
    out->rect_y = ReadLe16(data + 11);
    out->rect_w = ReadLe16(data + 13);
    out->rect_h = ReadLe16(data + 15);
    out->total_bytes = ReadLe32(data + 17);
    out->crc32 = ReadLe32(data + 21);
    return true;
}

void StreamParser::Reset() {
    state_ = State::kWaitMagic0;
    header_pos_ = 0;
    expected_payload_len_ = 0;
    body_.clear();
}

void StreamParser::Feed(const uint8_t* data, size_t len) {
    for (size_t i = 0; i < len; ++i) {
        const uint8_t byte = data[i];
        switch (state_) {
            case State::kWaitMagic0:
                if (byte == kMagic0) {
                    header_[0] = byte;
                    state_ = State::kWaitMagic1;
                }
                break;

            case State::kWaitMagic1:
                if (byte == kMagic1) {
                    header_[1] = byte;
                    header_pos_ = 2;
                    state_ = State::kHeader;
                } else if (byte != kMagic0) {
                    state_ = State::kWaitMagic0;
                }
                break;

            case State::kHeader:
                header_[header_pos_++] = byte;
                if (header_pos_ == kHeaderSize) {
                    expected_payload_len_ = ReadLe16(header_ + 5);
                    if (expected_payload_len_ > kMaxFramePayload) {
                        Reset();
                    } else {
                        body_.clear();
                        body_.reserve(expected_payload_len_ + kCrcSize);
                        state_ = State::kPayloadAndCrc;
                    }
                }
                break;

            case State::kPayloadAndCrc:
                body_.push_back(byte);
                if (body_.size() == static_cast<size_t>(expected_payload_len_) + kCrcSize) {
                    // Verify CRC16 over header[2..7] + payload
                    std::vector<uint8_t> crc_buf;
                    crc_buf.reserve(5 + expected_payload_len_);
                    crc_buf.insert(crc_buf.end(), header_ + 2, header_ + kHeaderSize);
                    crc_buf.insert(crc_buf.end(), body_.begin(), body_.begin() + expected_payload_len_);
                    const uint16_t computed = ComputeCrc16Ccitt(crc_buf.data(), crc_buf.size());
                    const uint16_t received = ReadLe16(body_.data() + expected_payload_len_);

                    if (computed == received && callback_) {
                        FramePacket pkt;
                        pkt.version = (header_[2] >> 4) & 0x0F;
                        pkt.flags = header_[2] & 0x0F;
                        pkt.type = static_cast<MsgType>(header_[3]);
                        pkt.seq = header_[4];
                        pkt.payload.assign(body_.begin(), body_.begin() + expected_payload_len_);
                        callback_(pkt);
                    }
                    Reset();
                }
                break;
        }
    }
}

bool DecompressZlib(const uint8_t* src, size_t src_len,
                    uint8_t* dst, size_t dst_cap, size_t* out_len) {
    const size_t result = tinfl_decompress_mem_to_mem(
        dst, dst_cap, src, src_len, TINFL_FLAG_PARSE_ZLIB_HEADER);
    if (result == TINFL_DECOMPRESS_MEM_TO_MEM_FAILED) {
        return false;
    }
    if (out_len != nullptr) {
        *out_len = result;
    }
    return true;
}

}  // namespace note4link
