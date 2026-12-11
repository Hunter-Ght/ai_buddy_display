# 08 · Provenance, licence and privacy

* **Source of the images**: a working LX04 running "PATECH MOD ROM V3" (`ro.build.display.id`), build
  `mi_lx04-userdebug 8.1.0 O11019 1658088462 test-keys`, built 2022-07-17 by `jenkins`, derived from Xiaomi's own
  engineering build. The images are a raw, read-only copy of that unit's partitions (`scripts/lx04_backup.sh`).
* **Rights**: the firmware belongs to Xiaomi and the ROM modifications to PATECH. The authors of this kit make no claim
  to it and do not know its redistribution terms. It was handed over privately between owners of the same hardware for
  their own devices. **Do not publish this kit, do not put it in a public repository, do not sell it.** If you
  want to share it widely, ask the ROM's author first.
* **Privacy**: the kit contains none of the source unit's serial number, MAC addresses, calibration, lock state,
  encryption header or user data. The *backup* you make of your own unit does contain yours — keep it private.
* **No guarantees**: flashing can render a device unusable. The tool is built around a verified full backup and a
  read-back check for that reason; it has been tested against a simulated disk, not yet on a second real unit.
* `getprop.sanitized.txt` in `reference/` is an allow-listed subset of the source unit's properties.

## Field test (second unit)
A stock LX04 (never flashed, USB debugging off) with a Toshiba eMMC of 3.69 GiB and the factory full A/B layout was
flashed from a Mac with this procedure: backup (two identical reads + boot areas), plan B on its own partition table,
write + read-back identical to the composed image, booted on its own preloader, `adb` root at first boot, every
per-unit partition byte-identical to its backup afterwards.

## Field test (third unit, 2026-12-10)
Another stock LX04, same eMMC size as the second: same result (plan B, verified, booted, per-unit data intact).
On the way, the first write was cut off after 16 MB because the unit was still in download mode from the backup
session, so the write began before the human's replug, and the replug interrupted it. The tool then started a
read-back session that caught the next replug. Both are fixed in v1.2.0: before each session the tool waits until
the speaker is unplugged, and a write that does not finish ends with exit 6 instead of an automatic read-back. The
rerun wrote and verified the unit; the composed image kept every per-unit region identical throughout.
`skip-login` was tested on this unit: setup skipped, launcher without sign-in, setup back with `--undo`.
