# 04 · Procedure in detail (what each command does)

All commands: `python3 tools/lx04_flash.py [--work DIR] [--mtk "CMD"] [--mtk-extra "ARGS"] [--dry-run] [--no-root] <command>`.

Every mtkclient session needs the unit in download mode once; on macOS it starts with a password dialog (mtkclient
runs as root there). Paths without spaces let the tool join several steps into one session (`mtk multi`).

### doctor
Checks Python, runs `mtk -h`, free disk (about 3.2× the eMMC + 2.5 GB), and the SHA-256 of every file in the kit
(`--quick` skips files over 50 MB).

### backup --out DIR [--once]
One session: `mtk rf DIR/flash.bin`, `mtk rf DIR/flash_second_read.bin`, then both preloaders. A read is complete when
its size equals the disk the unit's own GPT describes (the eMMC may be bigger or smaller than the reference's).
Refuses if the two reads differ. Writes `backup_manifest.json` (hashes, partition table). Read-only on the unit.
About 3.5 MB/s: ~18 minutes per full read, ~40 minutes in all. Complete files are kept, so it can be re-run safely.

### plan --backup DIR
Parses the GPT from `flash.bin`, compares to `kit.json`, works out where every partition will be on this unit
(`layout` in `work/plan.json`) and the new `userdata` size. Exit 0 = A/B, 3 = STOP.

### flash --backup DIR [--yes] [--with-preloader]
Requires: verified backup, plan for that very backup, verdict ≠ STOP, confirmation. Unpacks and checksums the images
(stops if any is damaged). Plan A: stages `<name>.bin` files and runs `mtk wl`; guard refuses any per-unit name.
Plan B: composes `work/composed_flash.bin` (the unit's own partition table adapted, see 03), proves per-unit regions
are unchanged, runs `mtk wf`. In the same session it reads the whole unit back to `work/after.bin` and then runs the
`verify-flash` checks on it, so a single replug covers write and verification (~40 minutes).
If the session ends before that read-back is complete (cable moved, dialog cancelled, handshake failure), `flash`
stops with **exit 6** instead of starting a new read-back session of its own (that used to catch the human's next
replug and spend 20 minutes reading a half-written unit). Then: unplug, run the same `flash` again.
If your mtkclient's `wl` expects another extension than `.bin`, pass `--ext img`.

### verify-flash --backup DIR [--reuse]
Reads the unit back (`work/after.bin`) and checks: whole disk equals the composed image (plan B), partition table is
the planned one, per-unit/kept partitions identical to the backup, every FLASH partition equals the kit image, WIPE
regions zero, slot-b zero (plan B). `--reuse` re-checks an existing `after.bin` without touching the unit.

### verify-boot [--backup DIR]
Over adb: `ro.build.display.id` contains `PATECH MOD ROM V3`, model `LX04`, slot `_a`, `adb shell` is root; with
`--backup` it also re-reads the per-unit partitions through adb and compares them with the backup. Prints the size of
`/data`. With several Android devices attached, set `ANDROID_SERIAL`.

### skip-login [--undo]  (optional, after verify-boot)
Over adb (root): marks Xiaomi's first-boot setup as done when nobody is signed in, so the speaker starts straight
to its home screen instead of "scan with the Xiaomi app to add this speaker". `--undo` brings that setup back, for
signing in. Details in `05-first-boot.md`. Changes three system settings and one component state; no partition.

### report --backup DIR
Writes `work/report.txt` without serials, MACs or per-unit data.

### restore --backup DIR [--yes] [--with-preloader]
`mtk wf flash.bin` (the unit's own full dump) and then reads back and compares. Only ever with the unit's *own* backup.

## Long sessions and agents
`backup`, `flash`, `verify-flash` and `restore` each hold one download-mode session for 20–40 minutes. Run them
detached with a log (`nohup python3 -u tools/lx04_flash.py … < /dev/null > log 2>&1 &`) and poll the log; a command
runner that kills them after a few minutes leaves the unit mid-session (see START_HERE, "Before anything").

## Interrupted runs
Every step is restartable. `backup` keeps complete files; `flash` can be re-run (same plan) and `verify-flash` tells
the truth about what is on the unit. An interrupted write leaves a mixed state: do not boot it — rerun `flash`, or
`restore`.
