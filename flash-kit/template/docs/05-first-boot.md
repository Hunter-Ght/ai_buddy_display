# 05 · First boot and verification

1. After `flash` (it verifies the read-back itself) says ALL PASS: unplug the USB cable, power the speaker from its
   normal adapter, then plug the USB data cable back into the computer **without any button**.
2. **Wait up to 10 minutes.** The first start formats and encrypts the wiped `userdata`; the screen may stay on a
   logo or boot animation for several minutes, and the system may restart once by itself.
3. Expected: the ROM's home screen. The build string is `PATECH MOD ROM V3`.
4. On the tested second unit `adb` came up by itself during the first boot, already root and authorised (this ROM is
   a userdebug build): `adb devices` listed it before the home screen appeared. If it does not: the ROM labels the
   build entry "连点我5次启用开发者模式" — Settings → About → tap it 5 times → Developer options → **USB debugging** on.
5. Connect the USB data cable, then on the computer: `adb devices` should list the speaker. Then run
   `python3 tools/lx04_flash.py verify-boot --backup <the backup folder>`.

## What "verify-boot ALL PASS" proves
* the running system is the flashed ROM (display id / model / device / slot `_a` / `mt8167`),
* `adb shell` is root (this ROM is a userdebug build),
* the unit's **own** `proinfo nvram persist protect1 protect2 seccfg frp` are still byte-identical to its original
  backup, i.e. it kept its own serial/MAC/calibration.

Also check by eye: `adb shell getprop ro.serialno` and the Wi-Fi MAC (`adb shell cat /sys/class/net/wlan0/address`)
must be **this unit's** (and different from the source unit's).

## Space
`verify-boot` prints the size of `/data`. Measured on the second unit (plan B, 3.69 GiB eMMC): `/data` 2.2 GB,
280 MB used right after the first boot (30 of the 65 system apps are compiled on the device then), **1.9 GB free**.
The system itself lives in its own partitions (`system_a` 710 MB used, `vendor_a` 245 MB) and takes nothing from it.

## Not part of this kit
Installing the companion app or anything else. The flash is complete once `verify-boot` passes. (The 小爱 LX04 AI
伴侣 Mac app does that next: with the speaker on USB, 「上手与连接」 shows 「一键装机并点亮」.)
