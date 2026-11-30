#include "usb_transport.h"

#include "driver/usb_serial_jtag.h"
#include "esp_log.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"

namespace note4link {

namespace {
constexpr char kTag[] = "note4_usb";
constexpr int64_t kUsbActiveTimeoutUs = 15LL * 1000 * 1000;
}  // namespace

esp_err_t UsbTransport::Init(RxCallback rx_cb) {
    rx_cb_ = std::move(rx_cb);

    usb_serial_jtag_driver_config_t cfg = USB_SERIAL_JTAG_DRIVER_CONFIG_DEFAULT();
    cfg.rx_buffer_size = 4096;
    cfg.tx_buffer_size = 1024;
    const esp_err_t err = usb_serial_jtag_driver_install(&cfg);
    if (err != ESP_OK) {
        ESP_LOGW(kTag, "USB Serial/JTAG install returned: %s", esp_err_to_name(err));
        return err;
    }

    xTaskCreate(RxTaskEntry, "note4_usb_rx", 4096, this, 6, nullptr);
    return ESP_OK;
}

void UsbTransport::RxTaskEntry(void* arg) {
    static_cast<UsbTransport*>(arg)->RxLoop();
}

void UsbTransport::RxLoop() {
    uint8_t buf[512];
    while (true) {
        const int n = usb_serial_jtag_read_bytes(buf, sizeof(buf), pdMS_TO_TICKS(100));
        if (n > 0) {
            last_rx_us_ = esp_timer_get_time();
            if (rx_cb_) {
                rx_cb_(buf, static_cast<size_t>(n));
            }
        }
    }
}

bool UsbTransport::Send(const uint8_t* data, size_t len) {
    if (!usb_serial_jtag_is_connected()) {
        return false;
    }
    const int written = usb_serial_jtag_write_bytes(data, len, pdMS_TO_TICKS(200));
    return written == static_cast<int>(len);
}

bool UsbTransport::IsHostActive() const {
    if (!usb_serial_jtag_is_connected()) {
        return false;
    }
    if (last_rx_us_ == 0) {
        return false;
    }
    return (esp_timer_get_time() - last_rx_us_) < kUsbActiveTimeoutUs;
}

}  // namespace note4link
