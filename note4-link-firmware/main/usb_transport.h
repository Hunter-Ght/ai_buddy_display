#ifndef NOTE4_LINK_USB_TRANSPORT_H_
#define NOTE4_LINK_USB_TRANSPORT_H_

#include <cstddef>
#include <cstdint>
#include <functional>

#include "esp_err.h"

namespace note4link {

class UsbTransport {
public:
    using RxCallback = std::function<void(const uint8_t* data, size_t len)>;

    esp_err_t Init(RxCallback rx_cb);
    bool Send(const uint8_t* data, size_t len);
    bool IsHostActive() const;

private:
    static void RxTaskEntry(void* arg);
    void RxLoop();

    RxCallback rx_cb_;
    int64_t last_rx_us_ = 0;
};

}  // namespace note4link

#endif  // NOTE4_LINK_USB_TRANSPORT_H_
