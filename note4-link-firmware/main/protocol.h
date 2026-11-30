#ifndef NOTE4_LINK_PROTOCOL_H_
#define NOTE4_LINK_PROTOCOL_H_

#include <cstddef>
#include <cstdint>
#include <functional>
#include <vector>

namespace note4link {

constexpr uint8_t kMagic0 = 0x4E;  // 'N'
constexpr uint8_t kMagic1 = 0x34;  // '4'
constexpr uint8_t kProtocolVersion = 1;
constexpr uint8_t kFwMajor = 1;
constexpr uint8_t kFwMinor = 0;
constexpr uint8_t kFwPatch = 0;

constexpr uint32_t kOtaSwitchConfirmMagic = 0x5A454354UL;  // "ZECT"
constexpr size_t kMaxFramePayload = 4096;
constexpr size_t kMaxCompressedImageBytes = 65536;
constexpr size_t kHeaderSize = 7;  // magic(2) + ver_flags(1) + type(1) + seq(1) + len(2)
constexpr size_t kCrcSize = 2;

// Host -> Device message types
enum class MsgType : uint8_t {
    kHello = 0x01,
    kStatusReq = 0x02,
    kFrameBegin = 0x03,
    kFrameChunk = 0x04,
    kFrameCommit = 0x05,
    kPlayChime = 0x06,
    kPairAuth = 0x07,
    kSleepCover = 0x08,
    kSwitchOtaSlot = 0x09,

    // Device -> Host message types
    kHelloAck = 0x81,
    kStatusAck = 0x82,
    kFrameAck = 0x83,
    kKeyEvent = 0x84,
    kPairResult = 0x85,
    kOtaSwitchAck = 0x86,
};

enum class TransportKind : uint8_t {
    kNone = 0,
    kBle = 1,
    kUsb = 2,
};

enum class FrameStatus : uint8_t {
    kOkDisplayed = 0,
    kCrcErr = 1,
    kOom = 2,
    kBusy = 3,
    kBadFormat = 4,
    kNeedRetransmit = 5,
    kAuthRequired = 6,
};

struct FramePacket {
    uint8_t version = kProtocolVersion;
    uint8_t flags = 0;
    MsgType type = MsgType::kHello;
    uint8_t seq = 0;
    std::vector<uint8_t> payload;
};

struct FrameBeginHeader {
    uint16_t frame_id = 0;
    uint16_t width = 400;
    uint16_t height = 300;
    uint8_t bpp = 4;          // 1 = 1bpp mono, 4 = 4bpp 16-gray
    uint8_t compression = 1;  // 0 = raw, 1 = zlib
    uint8_t refresh_mode = 0; // 0 = full, 1 = partial (1bpp only)
    uint16_t rect_x = 0;
    uint16_t rect_y = 0;
    uint16_t rect_w = 400;
    uint16_t rect_h = 300;
    uint32_t total_bytes = 0;
    uint32_t crc32 = 0;
};

uint16_t ComputeCrc16Ccitt(const uint8_t* data, size_t len);
uint32_t ComputeCrc32(const uint8_t* data, size_t len);

std::vector<uint8_t> EncodePacket(MsgType type, uint8_t seq,
                                  const uint8_t* payload, size_t len,
                                  uint8_t flags = 0);

bool ParseFrameBegin(const uint8_t* data, size_t len, FrameBeginHeader* out);

class StreamParser {
public:
    using PacketCallback = std::function<void(const FramePacket&)>;

    explicit StreamParser(PacketCallback cb) : callback_(std::move(cb)) {}

    void Feed(const uint8_t* data, size_t len);
    void Reset();

private:
    enum class State {
        kWaitMagic0,
        kWaitMagic1,
        kHeader,
        kPayloadAndCrc,
    };

    State state_ = State::kWaitMagic0;
    uint8_t header_[kHeaderSize] = {};
    size_t header_pos_ = 0;
    uint16_t expected_payload_len_ = 0;
    std::vector<uint8_t> body_;
    PacketCallback callback_;
};

// Decompresses zlib stream into out_buf (caller allocates expected_out_size bytes).
bool DecompressZlib(const uint8_t* src, size_t src_len,
                    uint8_t* dst, size_t dst_cap, size_t* out_len);

}  // namespace note4link

#endif  // NOTE4_LINK_PROTOCOL_H_
