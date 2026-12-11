# 01 · Install the host tools

Needed on the computer that is cabled to the speaker: **Python 3.8+** (the kit's tool) and **mtkclient** (the
MediaTek download-mode client). `adb` is only needed for `verify-boot`.

Always prefer upstream's current instructions: <https://github.com/bkerler/mtkclient> (`README-INSTALL.md`,
`README-WINDOWS.md`, `README-USAGE.md`). The macOS steps were run on a real unit; the Linux/Windows notes are a
summary of upstream and were not executed by the kit's authors.

## macOS (Apple Silicon or Intel) — tested on a real unit
```bash
bash tools/setup_mtkclient_macos.sh          # installs into ~/LX04-tools, no Homebrew needed
export MTK_CMD="$HOME/LX04-tools/mtk"
```
The script clones mtkclient into a private venv and works around three things that break it on a Mac
(details at the top of the script): libusb comes from the `libusb-package` wheel and is exposed under the name
mtkclient looks for (`libusb-1.0.so`); `mfusepy` is left out (without macFUSE it makes mtkclient crash at start,
and the kit never mounts anything); packages come from the official PyPI index, not a local mirror.

**Root on macOS.** The download-mode exploit needs raw USB access, which libusb only gets as root (otherwise
`[Errno 13] Access denied (insufficient permissions)` right after "Kamakiri Run"). The kit's tool therefore runs every
mtkclient session through the macOS password dialog (`osascript … with administrator privileges`) and gives the
files back to the user afterwards. The human types their login password once per session (backup, flash, and each
retry). `--no-root` turns this off (only useful when the whole tool already runs as root).

* If macOS asks to allow USB accessories, allow it. Plug directly into the Mac, not through a hub.

## Linux
```bash
sudo apt install python3 python3-venv git libusb-1.0-0 libfuse2
git clone https://github.com/bkerler/mtkclient && cd mtkclient
python3 -m venv .venv && . .venv/bin/activate && pip install -r requirements.txt
sudo cp Setup/Linux/*.rules /etc/udev/rules.d/ && sudo udevadm control -R && sudo udevadm trigger
sudo usermod -aG plugdev,dialout $USER      # log out and in again
sudo systemctl stop ModemManager            # it grabs MediaTek serial ports and breaks the handshake
```

## Windows
Follow upstream `README-WINDOWS.md`: install **UsbDk** and the MediaTek USB VCOM driver (upstream also offers an
automated installer). On Windows the tool adds `--noreconnect` to every `mtk` call automatically (community guides
for this speaker require it). Use PowerShell or CMD; the kit's tool runs with plain `python`.

## adb (for `verify-boot` and `skip-login`)
Android SDK platform-tools: <https://developer.android.com/tools/releases/platform-tools> (macOS also
`brew install android-platform-tools`). The tool finds `adb` on PATH or in the usual SDK folders
(`~/Library/Android/sdk/platform-tools`, `$ANDROID_HOME`).

## Agents
Run the tool outside any command sandbox (raw USB, the macOS password dialog, network for the install), and run
the long steps detached with a log. See START_HERE, "Before anything".

## Check
```bash
python3 tools/lx04_flash.py doctor
```
`doctor` also runs `mtk -h` and tells you if a command the kit uses (`rf`, `r`, `wl`, `wf`, `w`, `multi`) is not
mentioned (without `multi`, every step needs its own replug). If your mtkclient version names things differently, edit the `"mtk"` section of `kit.json` — that is the
only place the tool takes mtkclient syntax from.
