#ifndef NOTE4_LINK_OTA_DUAL_H_
#define NOTE4_LINK_OTA_DUAL_H_

#include <cstdint>

namespace note4link {

// Called at very early boot: checks if UP (GPIO39) + DOWN (GPIO18) are both held
// for >= 500 ms. If so and another valid OTA partition exists, switches the boot
// partition and reboots immediately into the other OS (e.g. Stock Zectrix 3.7.5).
void CheckEarlyDualBootCombo();

// Returns true if another valid OTA app partition exists to switch into.
bool IsDualBootAvailable();

// Returns active OTA slot index (0 = ota_0, 1 = ota_1, 0xFF = factory/unknown).
uint8_t ActiveOtaSlotIndex();

// Switches boot partition to the other valid OTA slot. If reboot is true, restarts.
bool SwitchToOtherOtaSlot(bool reboot, uint8_t* out_target_slot = nullptr);

}  // namespace note4link

#endif  // NOTE4_LINK_OTA_DUAL_H_
