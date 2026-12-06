# 04 · Procedure in detail (what each command does)

All commands: `python3 tools/lx04_flash.py [--work DIR] [--mtk "CMD"] [--mtk-extra "ARGS"] [--dry-run] <command>`.

### doctor
Checks Python, runs `mtk -h`, free disk (about 3.2× the eMMC + 2.5 GB), and the SHA-256 of every file in the kit
(`--quick` skips files over 50 MB).

### backup --out DIR [--once]
`mtk rf DIR/flash.bin` twice (second file `flash_second_read.bin`), plus the two preloaders. Refuses if the sizes are
wrong or the two reads differ. Writes `backup_manifest.json` (hashes, partition table). Read-only on the unit.
A full read of 3.64 GB over USB takes several minutes; it can be retried safely.

### plan --backup DIR
Parses the GPT from `flash.bin`, compares to `kit.json`, writes `work/plan.json`. Exit 0 = A/B, 3 = STOP.

### flash --backup DIR [--yes] [--with-preloader]
Requires: verified backup, plan for that very backup, verdict ≠ STOP, confirmation. Unpacks and checksums the images
(stops if any is damaged). Plan A: stages `<name>.bin` files and runs `mtk wl`; guard refuses any per-unit name.
Plan B: composes `work/composed_flash.bin`, proves per-unit regions are unchanged, runs `mtk wf`.
If your mtkclient's `rl` produces another extension than `.bin`, pass `--ext img`.

### verify-flash --backup DIR [--reuse]
Reads the unit back (`work/after.bin`) and checks: partition table (plan B), per-unit/kept partitions identical to the
backup, every FLASH partition equals the kit image, WIPE regions zero, slot-b zero (plan B). `--reuse` re-checks an
existing `after.bin` without touching the unit.

### verify-boot [--backup DIR]
Over adb: `ro.build.display.id` contains `PATECH MOD ROM V3`, model `LX04`, slot `_a`, `adb shell` is root; with
`--backup` it also re-reads the per-unit partitions through adb and compares them with the backup.

### report --backup DIR
Writes `work/report.txt` without serials, MACs or per-unit data.

### restore --backup DIR [--yes] [--with-preloader]
`mtk wf flash.bin` (the unit's own full dump) and then reads back and compares. Only ever with the unit's *own* backup.

## Interrupted runs
Every step is restartable. `backup` keeps complete files; `flash` can be re-run (same plan) and `verify-flash` tells
the truth about what is on the unit. An interrupted write leaves a mixed state: do not boot it — rerun `flash`, or
`restore`.
