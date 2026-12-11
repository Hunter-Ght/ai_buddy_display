# START HERE — LX04 flash kit (for the agent doing the flashing)

You have been handed a kit that puts **PATECH MOD ROM V3** (Android 8.1 userdebug, root `adb`) onto a
**Xiaomi LX04 "小爱触屏音箱"** (MediaTek MT8167). The human next to you owns the speaker and will do the physical
steps (buttons, cables). Your job is to run the steps below **in order**, stop where told to stop, and report honestly.

**Read this whole file first. Then `docs/03-partition-policy.md`.** Everything else is on demand.

> Status of this kit: the logic (backup → compare → plan → write → read back → verify → restore) is covered by
> offline tests against a simulated disk (`tests/`), and the whole procedure has been **run on a second physical
> unit from a Mac**: a stock LX04 with a different eMMC (Toshiba, 3.69 GiB vs the reference's 3.64 GiB) and the
> factory A/B layout → plan B → verified write → booted, root `adb`, its own serial/MAC intact, 1.9 GB free.
> A third unit (same eMMC) followed on 2026-12-10; what went wrong there on the way (an interrupted write, a
> replug caught by the wrong session) is now handled by the tool and described below.
> Still built around a mandatory full backup and read-back verification. Report anything that behaves differently.

## Before anything: can you run this at all? (agents read this)

Earlier agents failed here, not in the flashing logic. Check these four things first and tell the human if one
is not met; do not try to work around them.

1. **You need a real shell on the computer the speaker is cabled to, outside any sandbox.** mtkclient talks raw
   USB, and on macOS it runs as root through the system password dialog (`osascript … with administrator
   privileges`). A sandboxed command runner (no USB, no GUI dialogs, no network for the install step) cannot do
   either: it fails with "Access denied", "Handshake failed", or the dialog never appears. Ask the human to give you
   full access / run outside the sandbox for this task.
2. **Every download-mode session takes 20–40 minutes, longer than your tool's command timeout.** Never run `backup`,
   `flash`, `verify-flash` or `restore` as a normal foreground command: when your tool kills it after a few minutes,
   the password dialog disappears, or a root mtkclient keeps running without you. Start it **detached, with a log,
   and read the log**:
   ```bash
   nohup python3 -u tools/lx04_flash.py backup --out ~/LX04-backup-<name> < /dev/null > ~/lx04-backup.log 2>&1 &
   tail -n 20 ~/lx04-backup.log          # poll this; look for ">>> NOW:", "backup OK", "ALL PASS", "exit code"
   ```
   (`-u` keeps the log live; `< /dev/null` makes the tool stop cleanly instead of waiting for a keypress.)
3. **The human must be at the computer** when a session starts: on a Mac they type their login password into the
   dialog, then do the button routine. Tell them before you start the command, not after.
4. **Relay the tool's `>>>` lines to the human word for word, at the moment they appear.** In particular:
   * `>>> UNPLUG its USB cable and its power now`: the tool waits until the speaker is gone from USB before it starts
     mtkclient (a unit left attached is grabbed in a stale state and the session dies in seconds).
   * `>>> NOW: … hold VOLUME UP and plug the USB cable in`: only now may the human plug in. Not earlier.
   * After that the human must not touch the cable until the command has **finished** (write + read-back run in one
     session; a replug half-way cuts the write off).

**Stopping a session that runs as root** (e.g. a read you no longer need): `osascript -e 'do shell script "pkill -f
\"[m]tkclient/mtk.py\"" with administrator privileges'` (another password; the brackets keep pkill from matching
its own shell). Stopping the Python tool alone leaves mtkclient running as root. After stopping, have the human
unplug the speaker before the next command.

## Hard rules (never break these)

1. **Never write a per-unit partition**: `proinfo nvram persist protect1 protect2 seccfg frp` (and keep `kb dkb expdb
   flashinfo` as they are). They hold this speaker's serial number, Wi-Fi/Bluetooth MAC addresses, radio calibration
   and lock state. Two speakers with the same MAC is a real fault. The tool enforces this; do not work around it, and
   do not use other tools (SP Flash Tool "Format All", `mtk wl` on a folder you assembled, `mtk e`, `mtk wf` with
   another image) on this unit.
2. **Never flash before the backup is complete and verified** (`backup` prints "two independent reads are identical").
3. **Never run `flash` without the human's explicit OK**, given after you showed them the `plan` output.
4. **Never use another unit's backup to restore** (it would copy that unit's identity). Name backup folders clearly.
5. **Never upload, commit or send** this kit, a backup folder, or `work/` anywhere. They contain Xiaomi/PATECH firmware
   and (backup, work) the unit's serial/MAC; `work/hwparam.json` (written by mtkclient) holds its chip and eMMC IDs. `report` is the only thing that is safe to send back.
6. Do not unplug the unit while `mtkclient` is writing. Do not use a USB hub.
7. If a step fails and you are not sure why: **stop, keep the backup, report**. Do not improvise writes.

## What the kit contains

```
START_HERE.md            this file
给朋友的说明.md          short human guide (Chinese) - show it to the human
kit.json                 machine-readable reference: layout, partition classes, image hashes, mtk command templates
MANIFEST.sha256          checksums of every file in the kit
images/*.img.gz          the common partitions of the working unit (lk_a boot_a tee_a odmdtbo_a logo para system_a vendor_a)
images/preloader_*.gz    both eMMC boot-area preloaders (only used with --with-preloader, see below)
reference/               reference partition table, sanitized getprop, hardware of the source unit
tools/lx04_flash.py      the orchestrator (python3.8+, stdlib only)
tools/setup_mtkclient_macos.sh   installs mtkclient on a Mac (no Homebrew needed), see docs/01-install.md
docs/                    01 install - 02 download mode - 03 partition policy - 04 procedure - 05 first boot -
                         06 recovery - 07 troubleshooting - 08 provenance
tests/                   offline tests (fake mtkclient); run them if you modify the tool
```

NOT in the kit, by design: any per-unit partition, `metadata`, `userdata`, the source unit's serial/MAC/CID.

## The procedure

Work from the kit folder. Use a folder with ~12 GB free as `--work` (default `./work`).
Set the mtkclient command once: `export MTK_CMD="python3 /path/to/mtkclient/mtk.py"` (or put `mtk` on PATH).
On a Mac: `bash tools/setup_mtkclient_macos.sh`, then `export MTK_CMD="$HOME/LX04-tools/mtk"`. There every mtkclient
session starts with a **password dialog** (it needs root for USB): tell the human to type their login password.
Steps 1, 4, 5 run for a long time: start them detached with a log as shown above.

The human does the button routine (`docs/02`) **twice in all**: once for the backup, once for the write. Each
session takes about 40 minutes; tell them not to touch the cable meanwhile.

| # | Command | What it does | Expected | If not |
|---|---------|--------------|----------|--------|
| 0 | `python3 tools/lx04_flash.py doctor` | checks python, mtkclient, space, kit hashes | `doctor: ready` | install per `docs/01-install.md` |
| 1 | `python3 tools/lx04_flash.py backup --out ~/LX04-friend-backup` | **reads** the whole eMMC twice + both preloaders in one download-mode session (~40 min; `docs/02`) | `two independent reads are identical` and `backup OK` | reads differ → other cable/port, repeat. Nothing was written. |
| 2 | `python3 tools/lx04_flash.py plan --backup ~/LX04-friend-backup` | parses the unit's own partition table, works out the layout for this unit | `PLAN A` or `PLAN B` (a different eMMC size is fine, see 03) | `STOP` → **do not flash**; go to "Decision tree" |
| 3 | show the `plan` output to the human (incl. the new `userdata` size); **get a clear yes** | | | |
| 4 | `python3 tools/lx04_flash.py flash --backup ~/LX04-friend-backup --yes` | A: writes only the common partitions + wipes `metadata`/`userdata`. B: rewrites the unit's own partition table too (composed offline from its dump). Then reads the whole unit back **in the same session** and verifies it | `verify-flash: ALL PASS` | any `FAIL` → `docs/07-troubleshooting.md`; `verify-flash` re-reads; re-run step 4 once, else `restore` |
| 5 | (only if step 4 could not finish its read-back) `python3 tools/lx04_flash.py verify-flash --backup ~/LX04-friend-backup` | reads the unit back and compares byte for byte | `verify-flash: ALL PASS` | as above |
| 6 | unplug, connect the normal power adapter, plug the USB cable back in **without** a button; wait up to **10 minutes** (first boot formats user data) | | boot animation, then the ROM's home screen | `docs/05-first-boot.md` |
| 7 | `python3 tools/lx04_flash.py verify-boot --backup ~/LX04-friend-backup` (adb usually comes up by itself, already root; else `docs/05`) | checks the ROM identity over adb, re-reads the per-unit partitions, prints the free space | `verify-boot: ALL PASS` | |
| 8 | `python3 tools/lx04_flash.py report --backup ~/LX04-friend-backup` | writes `work/report.txt` | safe to send back | |
| 9 | *optional, ask the human:* `python3 tools/lx04_flash.py skip-login` | the speaker starts without the Xiaomi account sign-in (see `docs/05`, "Starting without a Xiaomi account"); `skip-login --undo` brings the sign-in back | `done: …` or `nothing to do: …` | |

`--dry-run` (before the subcommand) prints the `mtk` commands without running them.

### Decision tree

* **`flash` ends with exit 6 ("stopped before the write and read-back finished")** — the session was cut off
  (cable moved, dialog cancelled, handshake failure). The unit may be half-written: do not boot it. Have the human
  unplug it, then run the same `flash … --yes` again; it starts over (the composed image is reused) and waits for the
  replug. Its own backup and per-unit data are untouched. Two failures in a row → `docs/07`, or `restore`.
* **`plan` says STOP** — the unit differs from the reference in a way the tool will not guess at. Typical reasons are
  printed. Do **not** pass `--allow-extra` / `--allow-untouched-move` yourself: report the reasons (and the output of
  `report`) to the human, who decides. Different eMMC size is also a STOP (docs/03).
* **`verify-flash` passes but the unit does not boot** (stuck on the Xiaomi logo / reboot loop for > 10 min):
  the stock preloader may refuse the new chain. Run `flash ... --with-preloader --yes` once (it writes the preloaders
  from the kit; it needs the backup of the unit's own preloaders, which `backup` made). Then verify again.
  If still no boot → `restore`.
* **Boots, `adb` works, but the screen is black/garbled** — a different display/touch variant: the kit's
  `odmdtbo_a` is for the source unit's panel. Stop, report, `restore` if the human wants the original back.
* **Nothing at all, not even download mode** — `docs/06-recovery.md`.
* **Anything unexpected** — stop and report; the backup folder is your way back.

## What to tell the human (plain language)

Before each long step: "a password dialog will appear; type your Mac password; then wait until I say *now*
before you plug the speaker in". Before step 1: needs a USB *data* cable, the speaker unplugged from power, a Windows/Mac/Linux computer, ~30–60
minutes, and that the speaker's current system will be replaced (their data on it is erased; a full backup is taken
first). Before step 4: what the plan says, in one sentence. After: whether it booted, the `report`, and the
question of step 9 (start without a Xiaomi account, e.g. for a speaker given as a present).

## Reporting (send these back, nothing else)

`work/report.txt`, the last 30 lines of any step that failed, what the screen showed at first boot, the model sticker
(not the serial). The unit's eMMC vendor/date is shown by `mtkclient` while reading; include it if you see it.
