#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <ctime>
#include <mutex>
#include <string>
#include <vector>

#include "audio_codec.h"
#include "ble_transport.h"
#include "esp_heap_caps.h"
#include "esp_log.h"
#include "esp_mac.h"
#include "esp_random.h"
#include "esp_sleep.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/queue.h"
#include "freertos/task.h"
#include "nvs.h"
#include "nvs_flash.h"
#include "ota_dual.h"
#include "protocol.h"
#include "rtc_pcf8563.h"
#include "status_screen.h"
#include "usb_transport.h"
#include "zectrix_board.h"
#include "zectrix_epd.h"

namespace note4link {

namespace {

constexpr char kTag[] = "note4_link";
constexpr char kNvsNamespace[] = "note4_link";
constexpr char kNvsKeyPin[] = "pair_pin";

inline void WriteLe16(std::vector<uint8_t>& out, uint16_t v) {
    out.push_back(static_cast<uint8_t>(v & 0xFF));
    out.push_back(static_cast<uint8_t>((v >> 8) & 0xFF));
}

inline void WriteLe32(std::vector<uint8_t>& out, uint32_t v) {
    out.push_back(static_cast<uint8_t>(v & 0xFF));
    out.push_back(static_cast<uint8_t>((v >> 8) & 0xFF));
    out.push_back(static_cast<uint8_t>((v >> 16) & 0xFF));
    out.push_back(static_cast<uint8_t>((v >> 24) & 0xFF));
}

inline uint16_t ReadLe16(const uint8_t* p) {
    return static_cast<uint16_t>(p[0]) | (static_cast<uint16_t>(p[1]) << 8);
}

inline uint32_t ReadLe32(const uint8_t* p) {
    return static_cast<uint32_t>(p[0]) |
           (static_cast<uint32_t>(p[1]) << 8) |
           (static_cast<uint32_t>(p[2]) << 16) |
           (static_cast<uint32_t>(p[3]) << 24);
}

inline uint64_t ReadLe64(const uint8_t* p) {
    return static_cast<uint64_t>(ReadLe32(p)) |
           (static_cast<uint64_t>(ReadLe32(p + 4)) << 32);
}

struct PendingRenderJob {
    FrameBeginHeader header;
    TransportKind reply_transport = TransportKind::kBle;
    uint8_t reply_seq = 0;
    uint8_t* raw_pixels = nullptr;
    size_t raw_size = 0;
};

class Note4LinkApp {
public:
    void Run() {
        // Step 1: Check dual-boot combo (UP + DOWN held 500ms) before anything else.
        CheckEarlyDualBootCombo();

        InitNvs();
        LoadOrGeneratePin(false);
        InitDeviceIdentity();

        if (board_.Init() != ESP_OK) {
            ESP_LOGE(kTag, "Board init failed");
        }
        board_.SetPowerLed(true);

        zectrix_epd_config_t epd_cfg = {};
        zectrix_epd_get_default_config(&epd_cfg);
        ESP_ERROR_CHECK(zectrix_epd_new(&epd_cfg, &epd_));

        // Allocate PSRAM staging buffers for incoming compressed frames + raw display buffers.
        rx_stage_buf_ = static_cast<uint8_t*>(
            heap_caps_malloc(kMaxCompressedImageBytes, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT));
        raw_decode_buf_ = static_cast<uint8_t*>(
            heap_caps_malloc(ZECTRIX_EPD_4BPP_FRAME_BYTES, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT));
        white_clear_buf_ = static_cast<uint8_t*>(
            heap_caps_malloc(ZECTRIX_EPD_1BPP_FRAME_BYTES, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT));
        if (white_clear_buf_ != nullptr) {
            std::memset(white_clear_buf_, 0xFF, ZECTRIX_EPD_1BPP_FRAME_BYTES);
        }

        render_queue_ = xQueueCreate(2, sizeof(PendingRenderJob));
        xTaskCreate(RenderTaskEntry, "note4_epd_render", 6144, this, 5, nullptr);

        ble_parser_ = new StreamParser([this](const FramePacket& pkt) {
            HandlePacket(TransportKind::kBle, pkt);
        });
        usb_parser_ = new StreamParser([this](const FramePacket& pkt) {
            HandlePacket(TransportKind::kUsb, pkt);
        });

        ESP_ERROR_CHECK(ble_.Init(
            ble_name_,
            [this](const uint8_t* data, size_t len) {
                std::lock_guard<std::mutex> lock(rx_mutex_);
                ble_parser_->Feed(data, len);
            },
            [this](bool connected) {
                if (!connected) {
                    ble_authed_ = false;
                }
            }));

        usb_.Init([this](const uint8_t* data, size_t len) {
            std::lock_guard<std::mutex> lock(rx_mutex_);
            usb_parser_->Feed(data, len);
        });

        ShowWaitingStatus("BLE 5.0 + USB-C READY");

        // Main button & power-management loop
        int64_t last_activity_us = esp_timer_get_time();
        while (true) {
            ZectrixButtonEvent ev = {};
            if (board_.WaitButton(&ev, pdMS_TO_TICKS(250))) {
                last_activity_us = esp_timer_get_time();
                HandleButtonEvent(ev);
            }

            // Switch BLE back to low-power interval 10s after last frame activity.
            if (ble_fast_mode_ && (esp_timer_get_time() - last_frame_rx_us_) > 10LL * 1000 * 1000) {
                ble_.SetFastMode(false);
                ble_fast_mode_ = false;
            }
            (void)last_activity_us;
        }
    }

private:
    void InitNvs() {
        esp_err_t ret = nvs_flash_init();
        if (ret == ESP_ERR_NVS_NO_FREE_PAGES || ret == ESP_ERR_NVS_NEW_VERSION_FOUND) {
            ESP_ERROR_CHECK(nvs_flash_erase());
            ret = nvs_flash_init();
        }
        ESP_ERROR_CHECK(ret);
    }

    void LoadOrGeneratePin(bool force_regenerate) {
        nvs_handle_t h = 0;
        if (nvs_open(kNvsNamespace, NVS_READWRITE, &h) == ESP_OK) {
            char buf[16] = {};
            size_t len = sizeof(buf);
            if (!force_regenerate && nvs_get_str(h, kNvsKeyPin, buf, &len) == ESP_OK &&
                std::strlen(buf) == 6) {
                pairing_pin_ = buf;
                nvs_close(h);
                return;
            }
            const uint32_t pin_num = esp_random() % 1000000U;
            std::snprintf(buf, sizeof(buf), "%06lu", static_cast<unsigned long>(pin_num));
            pairing_pin_ = buf;
            nvs_set_str(h, kNvsKeyPin, buf);
            nvs_commit(h);
            nvs_close(h);
        } else {
            pairing_pin_ = "424242";
        }
    }

    void InitDeviceIdentity() {
        uint8_t mac[6] = {};
        esp_read_mac(mac, ESP_MAC_BT);
        char name_buf[32];
        std::snprintf(name_buf, sizeof(name_buf), "NOTE4-Link-%02X%02X", mac[4], mac[5]);
        ble_name_ = name_buf;
        char id_buf[24];
        std::snprintf(id_buf, sizeof(id_buf), "N4L-%02X%02X%02X%02X",
                      mac[2], mac[3], mac[4], mac[5]);
        device_id_ = id_buf;
    }

    std::string ReadRtcHhmm() {
        if (board_.rtc() == nullptr) {
            return "";
        }
        tm t = {};
        if (!board_.rtc()->GetTime(t)) {
            return "";
        }
        char buf[16];
        std::snprintf(buf, sizeof(buf), "%02d:%02d", t.tm_hour, t.tm_min);
        return buf;
    }

    void ShowWaitingStatus(const char* subtitle) {
        StatusScreenInfo info;
        info.ble_name = ble_name_;
        info.pairing_pin = pairing_pin_;
        info.paired = ble_authed_ || usb_.IsHostActive();
        info.dual_boot_ready = IsDualBootAvailable();
        info.active_slot = ActiveOtaSlotIndex();
        info.power = board_.ReadPowerSnapshot();
        info.rtc_hhmm = ReadRtcHhmm();
        info.subtitle = subtitle;
        std::lock_guard<std::mutex> lock(epd_mutex_);
        RenderWaitingScreen(epd_, info);
        has_1bpp_base_ = true;
    }

    bool SendReply(TransportKind transport, MsgType type, uint8_t seq,
                   const std::vector<uint8_t>& payload) {
        const std::vector<uint8_t> encoded =
            EncodePacket(type, seq, payload.data(), payload.size());
        if (transport == TransportKind::kUsb) {
            return usb_.Send(encoded.data(), encoded.size());
        }
        return ble_.Send(encoded.data(), encoded.size());
    }

    void HandlePacket(TransportKind transport, const FramePacket& pkt) {
        switch (pkt.type) {
            case MsgType::kHello: {
                // Sync PCF8563 RTC if host sent a valid unix timestamp (8B LE)
                if (pkt.payload.size() >= 8 && board_.rtc() != nullptr) {
                    const uint64_t ts = ReadLe64(pkt.payload.data());
                    if (ts > 1700000000ULL) {
                        const time_t t = static_cast<time_t>(ts);
                        tm utc_tm = {};
                        gmtime_r(&t, &utc_tm);
                        board_.rtc()->SetTime(utc_tm);
                    }
                }
                // USB-C is physically wired to the user's Mac so it is implicitly trusted;
                // BLE requires PAIR_AUTH unless already paired in this session.
                const bool authed = (transport == TransportKind::kUsb) || ble_authed_;
                const ZectrixPowerSnapshot pwr = board_.ReadPowerSnapshot();

                std::vector<uint8_t> ack;
                ack.reserve(24);
                ack.push_back(kFwMajor);
                ack.push_back(kFwMinor);
                ack.push_back(kFwPatch);
                ack.push_back(IsDualBootAvailable() ? 1 : 0);
                ack.push_back(ActiveOtaSlotIndex());
                ack.push_back(pwr.battery_valid ? pwr.battery_percent : 100);
                ack.push_back(pwr.charge.charging ? 1 : 0);
                ack.push_back(authed ? 1 : 0);
                // 16-byte fixed zero-padded device_id
                for (size_t i = 0; i < 16; ++i) {
                    ack.push_back(i < device_id_.size() ? static_cast<uint8_t>(device_id_[i]) : 0);
                }
                SendReply(transport, MsgType::kHelloAck, pkt.seq, ack);
                break;
            }

            case MsgType::kPairAuth: {
                bool ok = false;
                if (pkt.payload.size() >= 1) {
                    const size_t pin_len = pkt.payload[0];
                    if (pkt.payload.size() >= 1 + pin_len) {
                        const std::string supplied(
                            reinterpret_cast<const char*>(pkt.payload.data() + 1), pin_len);
                        ok = (supplied == pairing_pin_);
                    }
                }
                if (ok) {
                    ble_authed_ = true;
                }
                std::vector<uint8_t> res = {static_cast<uint8_t>(ok ? 1 : 0),
                                            static_cast<uint8_t>(ok ? 0 : 1)};
                SendReply(transport, MsgType::kPairResult, pkt.seq, res);
                break;
            }

            case MsgType::kStatusReq: {
                const ZectrixPowerSnapshot pwr = board_.ReadPowerSnapshot();
                std::vector<uint8_t> ack;
                ack.push_back(pwr.battery_valid ? pwr.battery_percent : 100);
                ack.push_back(pwr.charge.charging ? 1 : 0);
                WriteLe16(ack, pwr.battery_mv);
                ack.push_back(static_cast<uint8_t>(
                    transport == TransportKind::kBle ? ble_.ReadRssi() : 0));
                ack.push_back(static_cast<uint8_t>(transport));
                SendReply(transport, MsgType::kStatusAck, pkt.seq, ack);
                break;
            }

            case MsgType::kFrameBegin: {
                if (transport == TransportKind::kBle && !ble_authed_) {
                    SendFrameAck(transport, pkt.seq, 0, FrameStatus::kAuthRequired, 0);
                    break;
                }
                FrameBeginHeader hdr = {};
                if (!ParseFrameBegin(pkt.payload.data(), pkt.payload.size(), &hdr) ||
                    hdr.total_bytes == 0 || hdr.total_bytes > kMaxCompressedImageBytes) {
                    SendFrameAck(transport, pkt.seq, hdr.frame_id, FrameStatus::kBadFormat, 0);
                    break;
                }
                if (transport == TransportKind::kBle && !ble_fast_mode_) {
                    ble_.SetFastMode(true);
                    ble_fast_mode_ = true;
                }
                last_frame_rx_us_ = esp_timer_get_time();
                rx_header_ = hdr;
                rx_received_ = 0;
                rx_active_ = true;
                break;
            }

            case MsgType::kFrameChunk: {
                if (!rx_active_ || rx_stage_buf_ == nullptr || pkt.payload.size() < 6) {
                    break;
                }
                const uint16_t fid = ReadLe16(pkt.payload.data());
                const uint32_t offset = ReadLe32(pkt.payload.data() + 2);
                const size_t data_len = pkt.payload.size() - 6;
                if (fid != rx_header_.frame_id ||
                    offset + data_len > rx_header_.total_bytes) {
                    break;
                }
                std::memcpy(rx_stage_buf_ + offset, pkt.payload.data() + 6, data_len);
                rx_received_ = std::max<uint32_t>(rx_received_,
                                                  static_cast<uint32_t>(offset + data_len));
                last_frame_rx_us_ = esp_timer_get_time();
                break;
            }

            case MsgType::kFrameCommit: {
                if (!rx_active_ || rx_stage_buf_ == nullptr || raw_decode_buf_ == nullptr ||
                    pkt.payload.size() < 2) {
                    SendFrameAck(transport, pkt.seq, 0, FrameStatus::kBadFormat, 0);
                    break;
                }
                const uint16_t fid = ReadLe16(pkt.payload.data());
                rx_active_ = false;
                if (fid != rx_header_.frame_id || rx_received_ < rx_header_.total_bytes) {
                    SendFrameAck(transport, pkt.seq, fid, FrameStatus::kNeedRetransmit, rx_received_);
                    break;
                }
                const uint32_t crc = ComputeCrc32(rx_stage_buf_, rx_header_.total_bytes);
                if (crc != rx_header_.crc32) {
                    ESP_LOGW(kTag, "Frame %u CRC mismatch (got %08lx, exp %08lx)",
                             fid, static_cast<unsigned long>(crc),
                             static_cast<unsigned long>(rx_header_.crc32));
                    SendFrameAck(transport, pkt.seq, fid, FrameStatus::kCrcErr, 0);
                    break;
                }

                size_t raw_size = 0;
                if (rx_header_.compression == 1) {
                    if (!DecompressZlib(rx_stage_buf_, rx_header_.total_bytes,
                                        raw_decode_buf_, ZECTRIX_EPD_4BPP_FRAME_BYTES,
                                        &raw_size)) {
                        SendFrameAck(transport, pkt.seq, fid, FrameStatus::kBadFormat, 0);
                        break;
                    }
                } else {
                    if (rx_header_.total_bytes > ZECTRIX_EPD_4BPP_FRAME_BYTES) {
                        SendFrameAck(transport, pkt.seq, fid, FrameStatus::kOom, 0);
                        break;
                    }
                    std::memcpy(raw_decode_buf_, rx_stage_buf_, rx_header_.total_bytes);
                    raw_size = rx_header_.total_bytes;
                }

                PendingRenderJob job;
                job.header = rx_header_;
                job.reply_transport = transport;
                job.reply_seq = pkt.seq;
                job.raw_pixels = raw_decode_buf_;
                job.raw_size = raw_size;
                if (xQueueSend(render_queue_, &job, 0) != pdTRUE) {
                    SendFrameAck(transport, pkt.seq, fid, FrameStatus::kBusy, 0);
                }
                break;
            }

            case MsgType::kPlayChime: {
                if (pkt.payload.size() >= 2) {
                    PlaySimpleChime(pkt.payload[0], pkt.payload[1]);
                }
                break;
            }

            case MsgType::kSleepCover: {
                // Host is going to sleep; keep current static screen on e-paper and slow BLE.
                if (ble_fast_mode_) {
                    ble_.SetFastMode(false);
                    ble_fast_mode_ = false;
                }
                break;
            }

            case MsgType::kSwitchOtaSlot: {
                if (pkt.payload.size() >= 4 &&
                    ReadLe32(pkt.payload.data()) == kOtaSwitchConfirmMagic) {
                    uint8_t target_slot = 0xFF;
                    const bool ok = SwitchToOtherOtaSlot(false, &target_slot);
                    std::vector<uint8_t> ack = {static_cast<uint8_t>(ok ? 1 : 0), target_slot};
                    SendReply(transport, MsgType::kOtaSwitchAck, pkt.seq, ack);
                    if (ok) {
                        {
                            std::lock_guard<std::mutex> lock(epd_mutex_);
                            RenderMessageScreen(epd_, "SWITCHING OS...",
                                                "Rebooting into other OTA partition");
                        }
                        vTaskDelay(pdMS_TO_TICKS(300));
                        esp_restart();
                    }
                }
                break;
            }

            default:
                break;
        }
    }

    void SendFrameAck(TransportKind transport, uint8_t seq, uint16_t frame_id,
                      FrameStatus status, uint32_t next_offset) {
        std::vector<uint8_t> payload;
        payload.reserve(7);
        WriteLe16(payload, frame_id);
        payload.push_back(static_cast<uint8_t>(status));
        WriteLe32(payload, next_offset);
        SendReply(transport, MsgType::kFrameAck, seq, payload);
    }

    static void RenderTaskEntry(void* arg) {
        static_cast<Note4LinkApp*>(arg)->RenderLoop();
    }

    void RenderLoop() {
        PendingRenderJob job;
        while (true) {
            if (xQueueReceive(render_queue_, &job, portMAX_DELAY) != pdTRUE) {
                continue;
            }
            esp_err_t err = ESP_ERR_INVALID_ARG;
            {
                std::lock_guard<std::mutex> lock(epd_mutex_);
                if (job.header.bpp == 4 && job.raw_size == ZECTRIX_EPD_4BPP_FRAME_BYTES) {
                    // Official SSD2683 best practice: white 1bpp pre-clear reduces ghosting.
                    err = zectrix_epd_power_on(epd_);
                    if (err == ESP_OK && white_clear_buf_ != nullptr) {
                        err = zectrix_epd_refresh_full_1bpp(
                            epd_, white_clear_buf_, ZECTRIX_EPD_1BPP_FRAME_BYTES);
                    }
                    if (err == ESP_OK) {
                        err = zectrix_epd_refresh_full_4bpp(epd_, job.raw_pixels, job.raw_size);
                    }
                    zectrix_epd_power_off(epd_);
                    has_1bpp_base_ = false;
                } else if (job.header.bpp == 1 && job.header.refresh_mode == 1 && has_1bpp_base_) {
                    const zectrix_epd_rect_t rect = {
                        job.header.rect_x, job.header.rect_y,
                        job.header.rect_w, job.header.rect_h};
                    err = zectrix_epd_power_on(epd_);
                    if (err == ESP_OK) {
                        err = zectrix_epd_refresh_partial_1bpp(
                            epd_, &rect, job.raw_pixels, job.raw_size);
                    }
                    zectrix_epd_power_off(epd_);
                } else if (job.header.bpp == 1 && job.raw_size == ZECTRIX_EPD_1BPP_FRAME_BYTES) {
                    err = zectrix_epd_power_on(epd_);
                    if (err == ESP_OK) {
                        err = zectrix_epd_refresh_full_1bpp(epd_, job.raw_pixels, job.raw_size);
                    }
                    zectrix_epd_power_off(epd_);
                    has_1bpp_base_ = (err == ESP_OK);
                }
            }
            SendFrameAck(job.reply_transport, job.reply_seq, job.header.frame_id,
                         err == ESP_OK ? FrameStatus::kOkDisplayed : FrameStatus::kBadFormat, 0);
        }
    }

    void PlaySimpleChime(uint8_t chime_kind, uint8_t volume) {
        AudioCodec* codec = board_.PrepareAudio();
        if (codec == nullptr || !codec->valid()) {
            return;
        }
        codec->SetOutputVolume(std::min<int>(volume, 90));
        codec->EnableOutput(true);

        // Two-note gentle sine chime (16kHz mono PCM16)
        const float f1 = (chime_kind == 1) ? 880.0f : (chime_kind == 2 ? 523.25f : 659.25f);
        const float f2 = (chime_kind == 1) ? 1174.66f : (chime_kind == 2 ? 392.0f : 880.0f);
        constexpr int kSamples = 16000 / 8;  // 125ms per note
        std::vector<int16_t> pcm(kSamples * 2);
        for (int i = 0; i < kSamples * 2; ++i) {
            const float freq = (i < kSamples) ? f1 : f2;
            const int local = i % kSamples;
            const float env = std::sin(3.1415926f * static_cast<float>(local) / kSamples);
            const float s = std::sin(2.0f * 3.1415926f * freq * static_cast<float>(local) / 16000.0f);
            pcm[i] = static_cast<int16_t>(s * env * 12000.0f);
        }
        codec->OutputData(pcm);
        codec->EnableOutput(false);
    }

    void HandleButtonEvent(const ZectrixButtonEvent& ev) {
        // Long press DOWN powers off when unplugged or idle
        if (ev.button == ZectrixButton::kDown && ev.action == ZectrixButtonAction::kLongPress) {
            {
                std::lock_guard<std::mutex> lock(epd_mutex_);
                RenderMessageScreen(epd_, "NOTE4-LINK", "Sleeping... Press button to wake");
            }
            board_.SetPowerLed(false);
            board_.SetAudioPower(false);
            vTaskDelay(pdMS_TO_TICKS(100));
            board_.CutBatteryPower();
            vTaskDelay(pdMS_TO_TICKS(100));
            esp_deep_sleep_start();
            return;
        }

        // Long press OK while disconnected regenerates pairing PIN & redraws waiting screen
        if (ev.button == ZectrixButton::kOk && ev.action == ZectrixButtonAction::kLongPress &&
            !ble_.IsConnected() && !usb_.IsHostActive()) {
            LoadOrGeneratePin(true);
            ble_authed_ = false;
            ShowWaitingStatus("NEW PAIRING PIN GENERATED");
            return;
        }

        // Forward key press to active host (USB prioritized over BLE)
        const uint8_t key_code = (ev.button == ZectrixButton::kUp)
                                     ? 1
                                     : (ev.button == ZectrixButton::kDown ? 2 : 3);
        const uint8_t act_code = (ev.action == ZectrixButtonAction::kLongPress) ? 2 : 1;
        const std::vector<uint8_t> payload = {key_code, act_code};

        if (usb_.IsHostActive()) {
            SendReply(TransportKind::kUsb, MsgType::kKeyEvent, ++tx_seq_, payload);
        } else if (ble_.IsConnected()) {
            SendReply(TransportKind::kBle, MsgType::kKeyEvent, ++tx_seq_, payload);
        }
    }

    ZectrixBoard board_;
    zectrix_epd_handle_t epd_ = nullptr;
    BleTransport ble_;
    UsbTransport usb_;
    StreamParser* ble_parser_ = nullptr;
    StreamParser* usb_parser_ = nullptr;

    std::string ble_name_;
    std::string device_id_;
    std::string pairing_pin_;
    bool ble_authed_ = false;
    bool ble_fast_mode_ = false;
    bool has_1bpp_base_ = false;
    uint8_t tx_seq_ = 0;

    std::mutex rx_mutex_;
    std::mutex epd_mutex_;
    uint8_t* rx_stage_buf_ = nullptr;
    uint8_t* raw_decode_buf_ = nullptr;
    uint8_t* white_clear_buf_ = nullptr;
    FrameBeginHeader rx_header_ = {};
    uint32_t rx_received_ = 0;
    bool rx_active_ = false;
    int64_t last_frame_rx_us_ = 0;

    QueueHandle_t render_queue_ = nullptr;
};

}  // namespace

}  // namespace note4link

extern "C" void app_main(void) {
    static note4link::Note4LinkApp app;
    app.Run();
}
