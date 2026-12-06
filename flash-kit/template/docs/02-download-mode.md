# 02 · Putting the speaker into download mode (BROM)

MediaTek chips contain a small program in mask ROM ("BROM") that can talk over USB before any Android code runs. That
is what `mtkclient` uses. It does **not** need an unlocked bootloader, a custom recovery, or root.

## The routine (community-documented for the LX04/X04G)
1. Unplug the speaker's power adapter and USB cable. Wait 5 seconds. (The LX04 has no battery.)
2. **Press and hold VOLUME UP.**
3. Keep holding it and plug the USB **data** cable into the computer.
4. The command you started (`mtk ...` via the kit) should say it found the device. **Release the button then.**

The kit's tool prints this reminder before every step that needs it. Each separate `mtk` invocation needs the unit in
download mode again, so you may be asked to replug between steps. That is normal.

## If it is not detected
* Start the command **first**, then do the button routine (the tool waits).
* Try a different USB port (directly on the computer), a different cable (it must carry data).
* Try pressing and holding the button **before** inserting, for a full 5 s; try releasing at once vs. holding on.
* Try **no button at all**: plug the cable in and wait up to ~10 s. A unit whose preloader is damaged or absent
  shows up in BROM by itself for a moment right after power-on.
* macOS: close "Android File Transfer" / anything else claiming USB devices. Linux: stop ModemManager, udev rules
  (see `01-install.md`). Windows: UsbDk / MediaTek VCOM driver, and Device Manager should show a MediaTek port.
* Some mtkclient versions need `--serialport` or `--debugmode`; upstream README-USAGE has the details. Put extra
  arguments into the tool with `--mtk-extra "..."`.

## If you still cannot get in
Do not force anything. See `06-recovery.md` (last resort: a hardware test point, which means opening the case; the kit
does not document pinouts because the authors have not verified them).
