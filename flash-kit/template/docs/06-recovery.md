# 06 · Recovery

The download mode used here lives in the chip's mask ROM, so a bad flash can almost always be undone as long as the
computer can still see the speaker in download mode.

## Undo everything (back to the unit's original state)
```bash
python3 tools/lx04_flash.py restore --backup ~/LX04-friend-backup --yes
python3 tools/lx04_flash.py restore --backup ~/LX04-friend-backup --yes --with-preloader   # only if the preloader was changed
```
It writes the unit's own full dump back and reads it back to prove it is identical. **Only with this unit's backup.**

## Ladder when the speaker will not start
1. `verify-flash --reuse` / read it again: does the content match? If FAIL → `flash` again (once).
2. All PASS but no boot → `flash --with-preloader --yes`, verify again.
3. Still no boot → `restore` (add `--with-preloader` if step 2 was done). Original firmware returns.
4. Not detected in download mode at all:
   * hold VOLUME UP while plugging in, 5 s, different port/cable (see `02-download-mode.md`);
   * try **plugging in with no button**: a unit with a damaged preloader enters BROM by itself for a few seconds;
   * only then consider a hardware test point (opening the case). This kit does not describe pinouts it has not
     verified; look for a teardown of the "Xiaomi LX04 / X04G (MT8167)" and for mtkclient's notes on test points.

## If the original backup is damaged or missing
Do not guess. The speaker can be re-flashed with this kit's images plus *its own* per-unit partitions only if they
were backed up; without them it would boot with a default or empty identity (serial/MAC/calibration lost). That is why
`backup` is mandatory and why the folder must be kept somewhere safe.
