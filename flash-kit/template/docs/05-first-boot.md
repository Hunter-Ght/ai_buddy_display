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

## Starting without a Xiaomi account (optional: `skip-login`)
On the first boot the speaker stops at Xiaomi's own setup: terms → Wi-Fi → "scan with the 小爱音箱 app to add this
speaker". Whoever finishes it binds the speaker to **their** Xiaomi account. For a speaker that is a present, the
giver usually does not want that. After `verify-boot`:

```bash
python3 tools/lx04_flash.py skip-login          # starts without the sign-in from now on
python3 tools/lx04_flash.py skip-login --undo   # brings the Xiaomi setup back, to sign in
```
How: that setup (`com.xiaomi.mico.provision`) ends by setting the secure setting `initialized` = 1 and disabling its
own home screen; `skip-login` does the same while no Xiaomi account is on the speaker (otherwise it does nothing).
Xiaomi's privacy consent is left unset: whoever signs in later agrees to it in Xiaomi's own flow. Tested on a
flashed unit: it starts to the 小爱 home screen, no sign-in prompt, still after a reboot.

Without an account the speaker works as a display, AirPlay/DLNA receiver and Bluetooth speaker (with the companion
app); the 小爱同学 voice assistant, Xiaomi music/video and 米家 controls need the sign-in. The companion app's
「连接/设置」 drawer shows 「登录小米账号」 on such a speaker, which does what `--undo` does. The Mac app's 「一键装机」
also skips the sign-in by itself when nobody is signed in.

If someone already signed in on this speaker (e.g. the giver, while testing): remove the speaker in the 米家 app
first, or the next owner is told it is already bound.

## Not part of this kit
Installing the companion app or anything else. The flash is complete once `verify-boot` passes. (The 小爱 LX04 AI
伴侣 Mac app does that next: with the speaker on USB, 「上手与连接」 shows 「一键装机并点亮」.)
