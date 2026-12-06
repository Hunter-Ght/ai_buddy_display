# 01 · Install the host tools

Needed on the computer that is cabled to the speaker: **Python 3.8+** (the kit's tool) and **mtkclient** (the
MediaTek download-mode client). `adb` is only needed for `verify-boot`.

Always prefer upstream's current instructions: <https://github.com/bkerler/mtkclient> (`README-INSTALL.md`,
`README-WINDOWS.md`, `README-USAGE.md`). The notes below are a summary and were **not** executed by the kit's
authors (the PyPI mirror was unreachable from their machine).

## macOS (Apple Silicon or Intel)
```bash
brew install libusb python@3.12 git
git clone https://github.com/bkerler/mtkclient && cd mtkclient
python3.12 -m venv .venv && source .venv/bin/activate
pip install -r requirements.txt          # if a package fails to build (capstone), follow README-INSTALL.md
python3 mtk.py -h                        # must print the usage
export MTK_CMD="$PWD/.venv/bin/python $PWD/mtk.py"
```
* Upstream's macOS notes mention macFUSE (for mtkclient's mount feature). The kit never mounts anything, so it should
  not be needed; if mtkclient refuses to start without it, follow upstream's `README-INSTALL.md`.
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

## Check
```bash
python3 tools/lx04_flash.py doctor
```
`doctor` also runs `mtk -h` and tells you if a command the kit uses (`rf`, `r`, `wl`, `wf`, `w`, `reset`) is not
mentioned. If your mtkclient version names things differently, edit the `"mtk"` section of `kit.json` — that is the
only place the tool takes mtkclient syntax from.
