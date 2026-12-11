# 02 · Putting the speaker into download mode (BROM)

MediaTek chips contain a small program in mask ROM ("BROM") that can talk over USB before any Android code runs. That
is what `mtkclient` uses. It does **not** need an unlocked bootloader, a custom recovery, or root.

## The routine (community-documented for the LX04/X04G)
**Order matters: start the command first, with the speaker unplugged; plug in only when the tool says
`>>> NOW:`.** If the speaker is still attached when a session starts (still in download mode after the previous
session, or after a failed one), mtkclient grabs it at once in a stale state or fails the handshake and gives up
within seconds, so the human's replug then lands in the wrong place. The tool therefore checks USB first (macOS and
Linux) and waits, printing `>>> UNPLUG …`, until the speaker is gone.

1. Unplug the speaker's power adapter and USB cable. Wait 5 seconds. (The LX04 has no battery.)
2. **Press and hold VOLUME UP.**
3. Keep holding it and plug the USB **data** cable into the computer.
4. The command you started (`mtk ...` via the kit) should say it found the device. **Release the button then.**
5. Leave the cable alone until the command has **finished**. After the session the speaker stays in download mode
   (black screen); unplug it before the next command.

The kit's tool prints this reminder before every step that needs it. It bundles the work into as few download-mode
sessions as possible (`mtk multi`): **one** for the backup (two full reads + both boot areas, ~40 min), **one** for the
write + read-back (~40 min). Each session needs the button routine once.

On macOS a password dialog appears at the start of each session (mtkclient needs root there, see `01-install.md`):
type the login password, then do the button routine.

## If it keeps printing "Handshake failed"
A session that stopped half-way (e.g. the exploit failed because mtkclient had no root) leaves the chip in a state
where the next handshake fails forever, although the Mac still lists a "Generic CDC" MediaTek device (vid 0x0e8d,
pid 0x0003). Unplug, wait 5 s, and do the button routine again. While mtkclient is simply waiting with no unit in
download mode, an occasional "Handshake failed, retrying" is normal: it is probing the plugged-in speaker.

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
