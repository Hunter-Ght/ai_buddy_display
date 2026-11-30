#include "ota_dual.h"

#include "driver/gpio.h"
#include "esp_app_format.h"
#include "esp_log.h"
#include "esp_ota_ops.h"
#include "esp_partition.h"
#include "esp_system.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "zectrix_board_config.h"

namespace note4link {

namespace {

constexpr char kTag[] = "note4_ota_dual";

const esp_partition_t* FindOtherValidAppPartition(uint8_t* out_slot) {
    const esp_partition_t* running = esp_ota_get_running_partition();
    const esp_partition_t* next = esp_ota_get_next_update_partition(running);
    if (next == nullptr) {
        return nullptr;
    }

    // Verify there is actually a valid ESP-IDF app image header in the target slot.
    esp_app_desc_t desc = {};
    if (esp_ota_get_partition_description(next, &desc) != ESP_OK) {
        // Fallback: check ESP image magic byte 0xE9 at slot start (covers stock images
        // whose app_desc offset may differ slightly).
        uint8_t magic = 0;
        if (esp_partition_read(next, 0, &magic, 1) != ESP_OK || magic != 0xE9) {
            return nullptr;
        }
    }

    if (out_slot != nullptr) {
        if (next->subtype >= ESP_PARTITION_SUBTYPE_APP_OTA_0 &&
            next->subtype <= ESP_PARTITION_SUBTYPE_APP_OTA_15) {
            *out_slot = static_cast<uint8_t>(next->subtype - ESP_PARTITION_SUBTYPE_APP_OTA_0);
        } else {
            *out_slot = 0xFF;
        }
    }
    return next;
}

}  // namespace

void CheckEarlyDualBootCombo() {
    // Latch battery power first so releasing power button doesn't cut power during check.
    gpio_config_t latch_cfg = {};
    latch_cfg.pin_bit_mask = (1ULL << ZECTRIX_VBAT_LATCH);
    latch_cfg.mode = GPIO_MODE_OUTPUT;
    gpio_config(&latch_cfg);
    gpio_set_level(ZECTRIX_VBAT_LATCH, 1);

    gpio_config_t btn_cfg = {};
    btn_cfg.pin_bit_mask = (1ULL << ZECTRIX_BUTTON_UP) | (1ULL << ZECTRIX_BUTTON_DOWN);
    btn_cfg.mode = GPIO_MODE_INPUT;
    btn_cfg.pull_up_en = GPIO_PULLUP_ENABLE;
    gpio_config(&btn_cfg);

    // Sample for 500ms: both UP and DOWN must stay low (pressed).
    for (int i = 0; i < 10; ++i) {
        if (gpio_get_level(ZECTRIX_BUTTON_UP) != 0 ||
            gpio_get_level(ZECTRIX_BUTTON_DOWN) != 0) {
            return;
        }
        vTaskDelay(pdMS_TO_TICKS(50));
    }

    uint8_t target_slot = 0xFF;
    if (SwitchToOtherOtaSlot(false, &target_slot)) {
        ESP_LOGI(kTag, "Dual-boot combo detected! Switching to OTA slot %u and rebooting...",
                 static_cast<unsigned>(target_slot));
        vTaskDelay(pdMS_TO_TICKS(150));
        esp_restart();
    } else {
        ESP_LOGW(kTag, "Dual-boot combo pressed, but no other valid OTA image found");
    }
}

bool IsDualBootAvailable() {
    return FindOtherValidAppPartition(nullptr) != nullptr;
}

uint8_t ActiveOtaSlotIndex() {
    const esp_partition_t* running = esp_ota_get_running_partition();
    if (running == nullptr) {
        return 0xFF;
    }
    if (running->subtype >= ESP_PARTITION_SUBTYPE_APP_OTA_0 &&
        running->subtype <= ESP_PARTITION_SUBTYPE_APP_OTA_15) {
        return static_cast<uint8_t>(running->subtype - ESP_PARTITION_SUBTYPE_APP_OTA_0);
    }
    return 0xFF;
}

bool SwitchToOtherOtaSlot(bool reboot, uint8_t* out_target_slot) {
    uint8_t slot = 0xFF;
    const esp_partition_t* target = FindOtherValidAppPartition(&slot);
    if (target == nullptr) {
        return false;
    }
    const esp_err_t err = esp_ota_set_boot_partition(target);
    if (err != ESP_OK) {
        ESP_LOGE(kTag, "esp_ota_set_boot_partition failed: %s", esp_err_to_name(err));
        return false;
    }
    if (out_target_slot != nullptr) {
        *out_target_slot = slot;
    }
    if (reboot) {
        vTaskDelay(pdMS_TO_TICKS(150));
        esp_restart();
    }
    return true;
}

}  // namespace note4link
