#include "status_screen.h"

#include <cstdio>

#include "zectrix_canvas.h"

namespace note4link {

esp_err_t RenderWaitingScreen(zectrix_epd_handle_t epd, const StatusScreenInfo& info) {
    ZectrixCanvas canvas;
    canvas.Clear(true);

    // Top bar
    canvas.FillRect(0, 0, ZectrixCanvas::kWidth, 34, true);
    canvas.Text(14, 9, "NOTE4-LINK  BLE + USB-C", 1, true);

    char right_badge[32];
    if (info.power.battery_valid) {
        std::snprintf(right_badge, sizeof(right_badge), "%s %u%%",
                      info.power.charge.charging ? "CHG" : "BAT",
                      static_cast<unsigned>(info.power.battery_percent));
    } else {
        std::snprintf(right_badge, sizeof(right_badge), "USB");
    }
    const int badge_w = canvas.TextWidth(right_badge, 1);
    canvas.Text(ZectrixCanvas::kWidth - badge_w - 14, 9, right_badge, 1, true);

    // Main title & device identifier
    canvas.TextCentered(54, info.ble_name.c_str(), 2, false);
    canvas.Line(28, 92, ZectrixCanvas::kWidth - 28, 92, true);

    // Pairing PIN card
    canvas.Rect(46, 108, ZectrixCanvas::kWidth - 92, 92, true);
    canvas.Rect(48, 110, ZectrixCanvas::kWidth - 96, 88, true);
    canvas.TextCentered(120, info.paired ? "PAIRED  /  WAITING FOR MAC" : "PAIRING PIN", 1, false);
    canvas.TextCentered(144, info.pairing_pin.c_str(), 3, false);

    // Subtitle / RTC time
    if (!info.rtc_hhmm.empty()) {
        char line[64];
        std::snprintf(line, sizeof(line), "RTC %s   |   %s",
                      info.rtc_hhmm.c_str(), info.subtitle.c_str());
        canvas.TextCentered(218, line, 1, false);
    } else {
        canvas.TextCentered(218, info.subtitle.c_str(), 1, false);
    }

    // Bottom dual-boot & key legend
    canvas.Line(20, 250, ZectrixCanvas::kWidth - 20, 250, true);
    if (info.dual_boot_ready) {
        canvas.TextCentered(260, "DUAL-OS READY: Hold UP+DOWN at boot -> Stock 3.7.5", 1, false);
    } else {
        canvas.TextCentered(260, "Hold OK 5s: New PIN   |   Hold DOWN: Power Off", 1, false);
    }
    canvas.TextCentered(278, "Open 'NOTE4 AI Direct' on Mac to connect", 1, false);

    esp_err_t err = zectrix_epd_power_on(epd);
    if (err == ESP_OK) {
        err = zectrix_epd_refresh_full_1bpp(epd, canvas.data(), canvas.size());
    }
    zectrix_epd_power_off(epd);
    return err;
}

esp_err_t RenderMessageScreen(zectrix_epd_handle_t epd, const char* title, const char* body) {
    ZectrixCanvas canvas;
    canvas.Clear(true);
    canvas.Rect(16, 16, ZectrixCanvas::kWidth - 32, ZectrixCanvas::kHeight - 32, true);
    canvas.TextCentered(110, title, 2, false);
    canvas.TextCentered(162, body, 1, false);

    esp_err_t err = zectrix_epd_power_on(epd);
    if (err == ESP_OK) {
        err = zectrix_epd_refresh_full_1bpp(epd, canvas.data(), canvas.size());
    }
    zectrix_epd_power_off(epd);
    return err;
}

}  // namespace note4link
