# 07 · Troubleshooting

| Symptom | Likely cause | What to do |
|---------|--------------|-----------|
| `mtkclient not found` | not installed / not on PATH | `01-install.md`; or `--mtk "python3 /path/mtk.py"` / `MTK_CMD` |
| mtkclient waits forever for the device | download mode not entered | `02-download-mode.md` |
| `backup`: "the two reads … differ" | flaky cable / hub / port | other cable and port, no hub, repeat. Nothing was written. |
| `backup`: "read incomplete" | read stopped early (its size does not match the disk the unit's own GPT describes) | replug and run `backup` again; complete files are kept |
| "note: this unit's eMMC is …, the reference's …" | another eMMC batch | fine: `plan` adapts the layout (03) |
| macOS: `[Errno 13] Access denied (insufficient permissions)` after "Kamakiri Run" | mtkclient not running as root | the tool runs it as root via a password dialog; do not pass `--no-root`. Then replug (see next row) |
| "Handshake failed, retrying" for ever, Mac shows "Generic CDC" | chip stuck after a failed session | unplug 5 s, button routine again (02) |
| mtkclient: `OSError: Unable to find libfuse` | `mfusepy` installed without macFUSE | `pip uninstall mfusepy` (or use `tools/setup_mtkclient_macos.sh`) |
| mtkclient on macOS cannot find libusb | it looks for `libusb-1.0.so` | `tools/setup_mtkclient_macos.sh` sets this up |
| `plan`: STOP | layout / per-unit mismatch | report; `03-partition-policy.md` |
| `flash`: mtk error but exit 0 | mtkclient often exits 0 on failure | `flash` checks the read-back itself; `verify-flash` re-reads |
| `flash`: "no such partition" (wl) | file names or GPT parse differ in your mtkclient | check `mtk printgpt`; try `--ext img`; Plan B (wf) does not rely on names |
| `verify-flash`: FAIL on a FLASH partition | write incomplete | `flash` again once; same FAIL → report |
| `verify-flash`: FAIL on a per-unit partition | something wrote it | **stop**, `restore`, report the log |
| boots to logo, loops | preloader/lk chain mismatch | `flash --with-preloader`, else `restore` |
| boots, screen black, adb works | different panel variant | report; `restore` if wanted |
| boots, no adb | USB debugging off after the wipe | `05-first-boot.md`; try another cable |
| `adb` shows "unauthorized" | RSA prompt on the speaker's screen | accept it on the speaker |
| very slow reads/writes | USB 2 hub, weak cable | direct port, short cable |
| Windows: connection drops between commands | needs `--noreconnect` | added automatically; else `--mtk-extra "--noreconnect"` |

Logs of every `mtk` call are in `work/logs/`.
