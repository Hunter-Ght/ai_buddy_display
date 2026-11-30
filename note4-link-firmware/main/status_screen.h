#ifndef NOTE4_LINK_STATUS_SCREEN_H_
#define NOTE4_LINK_STATUS_SCREEN_H_

#include <cstdint>
#include <string>

#include "zectrix_board.h"
#include "zectrix_epd.h"

namespace note4link {

struct StatusScreenInfo {
    std::string ble_name;
    std::string pairing_pin;
    bool paired = false;
    bool dual_boot_ready = false;
    uint8_t active_slot = 0xFF;
    ZectrixPowerSnapshot power = {};
    std::string rtc_hhmm;
    std::string subtitle;
};

esp_err_t RenderWaitingScreen(zectrix_epd_handle_t epd, const StatusScreenInfo& info);
esp_err_t RenderMessageScreen(zectrix_epd_handle_t epd, const char* title, const char* body);

}  // namespace note4link

#endif  // NOTE4_LINK_STATUS_SCREEN_H_
