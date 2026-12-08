# 03 · What is written, what is never written, and why

Reference table: `reference/partitions.reference.txt` (27 partitions, 3.64 GB eMMC = 7,634,944 sectors).

| Class | Partitions | Policy |
|-------|------------|--------|
| **FLASH** (identical on every unit) | `lk_a boot_a tee_a odmdtbo_a logo para system_a vendor_a` | written from `images/` |
| **UNIT-PRIVATE** | `proinfo nvram persist protect1 protect2 seccfg frp` | **never written, never read out of this unit's backup into any other unit.** Serial, Wi-Fi/BT MAC, radio calibration, lock state, factory-reset protection. |
| **kept as is** | `kb dkb expdb flashinfo` | not written (key blobs / crash logs / flash tool info) |
| **WIPED** | `metadata`, `userdata` (first 16 MiB) | zero-filled. `metadata` holds the disk-encryption header of the *source* unit; the new system initialises both on first boot. |
| **unused slot b** | `lk_b boot_b tee_b odmdtbo_b system_b vendor_b` | the ROM only runs slot a (`para` selects `_a`). Left alone in plan A; zero-filled in plan B (their place on disk changes) |
| **preloaders** | eMMC boot areas `mmcblk0boot0/1` | only with `--with-preloader` (see below) |

## Plan A / Plan B / STOP

* **PLAN A** — the unit's own partition table equals the reference exactly. Only the FLASH partitions and the WIPE
  set are written (`mtk wl`). The partition table is untouched.
* **PLAN B** — every per-unit partition is exactly where the reference has it, but other partitions differ
  (typically a stock full A/B layout), the disk has another size, or a kept partition sits elsewhere. The tool builds
  a complete new flash image *offline* from the unit's own dump: **the unit's own partition table** with the kit's
  partitions moved to their reference places, the FLASH images, slot b cleared, the WIPE set zeroed; per-unit and
  kept regions are copied byte-identical and proven identical before anything is written. It is written with
  `mtk wf` and read back in the same session; the read-back must equal the composed image byte for byte.
* **STOP** — a per-unit partition missing or somewhere else, a disk too small for the layout, or partitions the
  reference does not know. The tool will not guess. A human decides:
  - *extra partitions*: if they certainly hold nothing per-unit, `plan --allow-extra name1,name2` (they stay where
    they are, like kept partitions)
  - *per-unit partition moved*: do not flash with this kit.
  - *different disk size*: fine. Plan B rewrites **the unit's own** partition table (its own disk/partition GUIDs,
    names, attributes): every partition the kit writes, wipes or clears goes to its reference position, every
    per-unit and kept partition (incl. `flashinfo` at the end of the disk) stays exactly where the unit has it, and
    `userdata` runs from its reference start up to the next kept partition. A bigger eMMC simply gives a bigger
    `userdata`; a disk too small for that layout (overlap, or `userdata` below half the reference) is a STOP.
    Seen on a real second unit: Toshiba eMMC, 3.69 GiB (reference 3.64 GiB), stock full A/B layout
    (`system_b` 896 MiB, `vendor_b` 256 MiB, `userdata` 1.2 GiB) → plan B → `userdata` 2.3 GiB, booted on its own
    preloader, 1.9 GB free after first boot.

## Preloader
Both eMMC boot areas hold a preloader (first-stage bootloader; it also carries RAM/eMMC timing tables and the
signature checks of the next stage). The kit does **not** write them by default: the unit's own preloader is known to
start that unit's own RAM and eMMC. `plan` says whether the unit's preloaders are byte-identical to the reference's.
If the system does not start after a verified write, `flash --with-preloader` writes the kit's preloaders (a mismatch
with the unit's RAM/eMMC could fail to boot — the backup of the unit's own preloaders exists and `restore
--with-preloader` puts them back). Naming: Linux `mmcblk0boot0` = mtkclient `--parttype boot1`;
`mmcblk0boot1` = `--parttype boot2`.

## Why a late-batch unit is not excluded
The unit the firmware came from has a Samsung eMMC dated **10/2021**, i.e. a late production run, and runs this ROM.
So "only the earliest batch can be flashed" is not supported by this evidence. Hardware does vary between batches
(eMMC vendor, possibly panel/touch), which is why the tool compares everything before writing and why a full backup
is mandatory.
