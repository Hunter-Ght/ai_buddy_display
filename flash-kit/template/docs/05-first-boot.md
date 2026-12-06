# 05 · First boot and verification

1. After `verify-flash` says ALL PASS: unplug the USB cable from the computer, power the speaker from its normal
   adapter.
2. **Wait up to 10 minutes.** The first start formats and encrypts the wiped `userdata`; the screen may stay on a
   logo or boot animation for several minutes, and the system may restart once by itself.
3. Expected: the ROM's home screen. The build string is `PATECH MOD ROM V3`.
4. Developer options: the ROM labels the build entry "连点我5次启用开发者模式". Settings → About → tap that entry 5 times →
   Developer options → turn **USB debugging** on. (The wipe also clears whatever the unit had before, so it may or may not already be on.)
5. Connect the USB data cable, then on the computer: `adb devices` should list the speaker. Then run
   `python3 tools/lx04_flash.py verify-boot --backup <the backup folder>`.

## What "verify-boot ALL PASS" proves
* the running system is the flashed ROM (display id / model / device / slot `_a` / `mt8167`),
* `adb shell` is root (this ROM is a userdebug build),
* the unit's **own** `proinfo nvram persist protect1 protect2 seccfg frp` are still byte-identical to its original
  backup, i.e. it kept its own serial/MAC/calibration.

Also check by eye: `adb shell getprop ro.serialno` and the Wi-Fi MAC (`adb shell cat /sys/class/net/wlan0/address`)
must be **this unit's** (and different from the source unit's).

## Not part of this kit
Installing the companion app or anything else. The flash is complete once `verify-boot` passes.
