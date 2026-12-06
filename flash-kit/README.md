# flash-kit — hand-over package for flashing an LX04

Source of the package that lets another person (or their agent) flash PATECH MOD ROM V3 onto their own
Xiaomi LX04 speaker via MediaTek download mode (`mtkclient`). **This folder holds only the tool, docs and tests.
The firmware images are never committed**: the built package contains Xiaomi/PATECH firmware and is for private
hand-over only.

```
flash-kit/template/   what ends up in the package: START_HERE.md, 给朋友的说明.md, docs/, tools/lx04_flash.py
flash-kit/tests/      offline tests with a fake mtkclient (run_tests.py) and a real-size simulation (simulate_real.py)
scripts/lx04_backup.sh      read-only dump of a speaker whose adb shell is root (source of the images)
scripts/build_flash_kit.py  turns such a dump into the package
```

## Build
```bash
scripts/lx04_backup.sh                                    # -> ~/LX04-backup/<id>   (never published)
python3 scripts/build_flash_kit.py ~/LX04-backup/<id> ~/LX04-flash-kit
# -> ~/LX04-flash-kit/LX04-flash-kit-v1.0.0/ and .tar (+ .tar.sha256)
```
Only partitions that are identical on every unit are packaged; per-unit partitions, `metadata` and `userdata`
are never copied (see `template/docs/03-partition-policy.md`).

## Test
```bash
python3 flash-kit/tests/run_tests.py                                   # logic, ~5 s
python3 flash-kit/tests/simulate_real.py ~/LX04-backup/<id> ~/LX04-flash-kit/LX04-flash-kit-v1.0.0   # real sizes, ~1 min
```
Neither touches a speaker. What is **not** verified yet: the real `mtkclient` command syntax and behaviour on a
second physical unit (taken from its documentation). The first friend's run should be treated as the real test.
