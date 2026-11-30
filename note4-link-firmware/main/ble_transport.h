#ifndef NOTE4_LINK_BLE_TRANSPORT_H_
#define NOTE4_LINK_BLE_TRANSPORT_H_

#include <cstddef>
#include <cstdint>
#include <functional>
#include <string>

#include "esp_err.h"

namespace note4link {

// Custom 128-bit UUIDs (canonical big-endian strings for macOS CoreBluetooth):
// Service : 7a656374-7269-7800-4e34-000000000001
// RX Char : 7a656374-7269-7800-4e34-000000000002 (Write / Write Without Response)
// TX Char : 7a656374-7269-7800-4e34-000000000003 (Notify)

class BleTransport {
public:
    using RxCallback = std::function<void(const uint8_t* data, size_t len)>;
    using ConnCallback = std::function<void(bool connected)>;

    esp_err_t Init(const std::string& device_name, RxCallback rx_cb, ConnCallback conn_cb);
    bool Send(const uint8_t* data, size_t len);
    bool IsConnected() const;
    int8_t ReadRssi() const;

    // Request fast (15ms) interval during image upload or slow (200ms) interval when idle.
    void SetFastMode(bool fast);

private:
    std::string device_name_;
};

}  // namespace note4link

#endif  // NOTE4_LINK_BLE_TRANSPORT_H_
