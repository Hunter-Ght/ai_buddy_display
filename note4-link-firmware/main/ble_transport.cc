#include "ble_transport.h"

#include <algorithm>
#include <atomic>
#include <cstring>

#include "esp_log.h"
#include "host/ble_hs.h"
#include "host/ble_uuid.h"
#include "host/util/util.h"
#include "nimble/nimble_port.h"
#include "nimble/nimble_port_freertos.h"
#include "services/gap/ble_svc_gap.h"
#include "services/gatt/ble_svc_gatt.h"

namespace note4link {

namespace {

constexpr char kTag[] = "note4_ble";

// Little-endian NimBLE representation of 7a656374-7269-7800-4e34-00000000000{1,2,3}
static const ble_uuid128_t kSvcUuid =
    BLE_UUID128_INIT(0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x34, 0x4e,
                     0x00, 0x78, 0x69, 0x72, 0x74, 0x63, 0x65, 0x7a);
static const ble_uuid128_t kRxUuid =
    BLE_UUID128_INIT(0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x34, 0x4e,
                     0x00, 0x78, 0x69, 0x72, 0x74, 0x63, 0x65, 0x7a);
static const ble_uuid128_t kTxUuid =
    BLE_UUID128_INIT(0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x34, 0x4e,
                     0x00, 0x78, 0x69, 0x72, 0x74, 0x63, 0x65, 0x7a);

struct BleRuntime {
    std::string name;
    BleTransport::RxCallback rx_cb;
    BleTransport::ConnCallback conn_cb;
    uint8_t own_addr_type = 0;
    uint16_t tx_val_handle = 0;
    std::atomic<uint16_t> conn_handle{BLE_HS_CONN_HANDLE_NONE};
    std::atomic<uint16_t> att_mtu{23};
    std::atomic<bool> notify_enabled{false};
};

BleRuntime g_ble;

void StartAdvertising();

int GattAccessCallback(uint16_t conn_handle, uint16_t attr_handle,
                       struct ble_gatt_access_ctxt* ctxt, void* arg) {
    (void)conn_handle;
    (void)attr_handle;
    (void)arg;
    if (ctxt->op == BLE_GATT_ACCESS_OP_WRITE_CHR) {
        const uint16_t total = OS_MBUF_PKTLEN(ctxt->om);
        if (total > 0 && g_ble.rx_cb) {
            std::vector<uint8_t> buf(total);
            uint16_t copied = 0;
            if (ble_hs_mbuf_to_flat(ctxt->om, buf.data(), total, &copied) == 0) {
                g_ble.rx_cb(buf.data(), copied);
            }
        }
        return 0;
    }
    return BLE_ATT_ERR_UNLIKELY;
}

const struct ble_gatt_svc_def kGattServices[] = {
    {
        .type = BLE_GATT_SVC_TYPE_PRIMARY,
        .uuid = &kSvcUuid.u,
        .characteristics = (struct ble_gatt_chr_def[]){
            {
                .uuid = &kRxUuid.u,
                .access_cb = GattAccessCallback,
                .flags = BLE_GATT_CHR_F_WRITE | BLE_GATT_CHR_F_WRITE_NO_RSP,
            },
            {
                .uuid = &kTxUuid.u,
                .access_cb = GattAccessCallback,
                .flags = BLE_GATT_CHR_F_NOTIFY,
                .val_handle = &g_ble.tx_val_handle,
            },
            {0},
        },
    },
    {0},
};

int GapEventCallback(struct ble_gap_event* event, void* arg) {
    (void)arg;
    switch (event->type) {
        case BLE_GAP_EVENT_CONNECT:
            if (event->connect.status == 0) {
                const uint16_t handle = event->connect.conn_handle;
                g_ble.conn_handle.store(handle);
                g_ble.att_mtu.store(23);
                ESP_LOGI(kTag, "BLE connected (handle=%u)", handle);
                // Prefer 2M PHY for fast 4bpp grayscale image transfer.
                ble_gap_set_prefered_le_phy(handle, BLE_GAP_LE_PHY_2M_MASK,
                                            BLE_GAP_LE_PHY_2M_MASK,
                                            BLE_GAP_LE_PHY_CODED_ANY);
                if (g_ble.conn_cb) {
                    g_ble.conn_cb(true);
                }
            } else {
                StartAdvertising();
            }
            return 0;

        case BLE_GAP_EVENT_DISCONNECT:
            ESP_LOGI(kTag, "BLE disconnected (reason=%d)", event->disconnect.reason);
            g_ble.conn_handle.store(BLE_HS_CONN_HANDLE_NONE);
            g_ble.notify_enabled.store(false);
            if (g_ble.conn_cb) {
                g_ble.conn_cb(false);
            }
            StartAdvertising();
            return 0;

        case BLE_GAP_EVENT_MTU:
            g_ble.att_mtu.store(event->mtu.value);
            ESP_LOGI(kTag, "BLE MTU negotiated: %u", event->mtu.value);
            return 0;

        case BLE_GAP_EVENT_SUBSCRIBE:
            if (event->subscribe.attr_handle == g_ble.tx_val_handle) {
                g_ble.notify_enabled.store(event->subscribe.cur_notify != 0);
            }
            return 0;

        case BLE_GAP_EVENT_ADV_COMPLETE:
            StartAdvertising();
            return 0;

        default:
            return 0;
    }
}

void StartAdvertising() {
    struct ble_hs_adv_fields fields = {};
    fields.flags = BLE_HS_ADV_F_DISC_GEN | BLE_HS_ADV_F_BREDR_UNSUP;
    fields.tx_pwr_lvl_is_present = 1;
    fields.tx_pwr_lvl = BLE_HS_ADV_TX_PWR_LVL_AUTO;
    fields.name = reinterpret_cast<const uint8_t*>(g_ble.name.c_str());
    fields.name_len = static_cast<uint8_t>(g_ble.name.size());
    fields.name_is_complete = 1;
    ble_gap_adv_set_fields(&fields);

    struct ble_hs_adv_fields rsp = {};
    rsp.uuids128 = &kSvcUuid;
    rsp.num_uuids128 = 1;
    rsp.uuids128_is_complete = 1;
    ble_gap_adv_rsp_set_fields(&rsp);

    struct ble_gap_adv_params adv_params = {};
    adv_params.conn_mode = BLE_GAP_CONN_MODE_UND;
    adv_params.disc_mode = BLE_GAP_DISC_MODE_GEN;
    adv_params.itvl_min = BLE_GAP_ADV_FAST_INTERVAL1_MIN;
    adv_params.itvl_max = BLE_GAP_ADV_FAST_INTERVAL1_MAX;

    ble_gap_adv_start(g_ble.own_addr_type, nullptr, BLE_HS_FOREVER,
                      &adv_params, GapEventCallback, nullptr);
}

void OnBleSync() {
    ble_hs_util_ensure_addr(0);
    ble_hs_id_infer_auto(0, &g_ble.own_addr_type);
    StartAdvertising();
}

void OnBleReset(int reason) {
    ESP_LOGW(kTag, "NimBLE host reset: %d", reason);
}

void NimbleHostTask(void* param) {
    (void)param;
    nimble_port_run();
    nimble_port_freertos_deinit();
}

}  // namespace

esp_err_t BleTransport::Init(const std::string& device_name, RxCallback rx_cb,
                             ConnCallback conn_cb) {
    device_name_ = device_name;
    g_ble.name = device_name;
    g_ble.rx_cb = std::move(rx_cb);
    g_ble.conn_cb = std::move(conn_cb);

    esp_err_t err = nimble_port_init();
    if (err != ESP_OK) {
        return err;
    }

    ble_hs_cfg.reset_cb = OnBleReset;
    ble_hs_cfg.sync_cb = OnBleSync;
    ble_att_set_preferred_mtu(517);

    ble_svc_gap_init();
    ble_svc_gatt_init();
    ble_gatts_count_cfg(kGattServices);
    ble_gatts_add_svcs(kGattServices);
    ble_svc_gap_device_name_set(g_ble.name.c_str());

    nimble_port_freertos_init(NimbleHostTask);
    return ESP_OK;
}

bool BleTransport::Send(const uint8_t* data, size_t len) {
    const uint16_t handle = g_ble.conn_handle.load();
    if (handle == BLE_HS_CONN_HANDLE_NONE || !g_ble.notify_enabled.load()) {
        return false;
    }
    const size_t chunk_cap = std::max<size_t>(20, g_ble.att_mtu.load() - 3);
    size_t offset = 0;
    while (offset < len) {
        const size_t piece = std::min(chunk_cap, len - offset);
        struct os_mbuf* om = ble_hs_mbuf_from_flat(data + offset, static_cast<uint16_t>(piece));
        if (om == nullptr) {
            return false;
        }
        const int rc = ble_gatts_notify_custom(handle, g_ble.tx_val_handle, om);
        if (rc != 0) {
            return false;
        }
        offset += piece;
    }
    return true;
}

bool BleTransport::IsConnected() const {
    return g_ble.conn_handle.load() != BLE_HS_CONN_HANDLE_NONE;
}

int8_t BleTransport::ReadRssi() const {
    const uint16_t handle = g_ble.conn_handle.load();
    if (handle == BLE_HS_CONN_HANDLE_NONE) {
        return 0;
    }
    int8_t rssi = 0;
    if (ble_gap_conn_rssi(handle, &rssi) == 0) {
        return rssi;
    }
    return 0;
}

void BleTransport::SetFastMode(bool fast) {
    const uint16_t handle = g_ble.conn_handle.load();
    if (handle == BLE_HS_CONN_HANDLE_NONE) {
        return;
    }
    struct ble_gap_upd_params params = {};
    if (fast) {
        // 15ms connection interval for rapid image upload
        params.itvl_min = 12;
        params.itvl_max = 12;
        params.latency = 0;
        params.supervision_timeout = 400;
    } else {
        // 200ms-300ms low-power idle interval
        params.itvl_min = 160;
        params.itvl_max = 240;
        params.latency = 2;
        params.supervision_timeout = 600;
    }
    ble_gap_update_params(handle, &params);
}

}  // namespace note4link
