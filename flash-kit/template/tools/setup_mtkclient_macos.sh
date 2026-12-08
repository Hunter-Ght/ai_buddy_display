#!/bin/bash
# Installs mtkclient for the LX04 flash kit on macOS, without Homebrew, and prints the MTK_CMD to use.
#
#   bash tools/setup_mtkclient_macos.sh [install dir, default ~/LX04-tools]
#
# What it handles (all seen on a real Mac):
#  * Homebrew is optional: libusb comes from the `libusb-package` wheel inside a private venv.
#  * mtkclient looks for a library called "libusb-1.0.so" on macOS too: a symlink with that name
#    points at the wheel's dylib, and the wrapper puts it on DYLD_FALLBACK_LIBRARY_PATH.
#  * `mfusepy` (only for mtkclient's mount feature) raises OSError at import without macFUSE, which
#    stops mtkclient entirely; the kit never mounts anything, so it is left out.
#  * A pip mirror in ~/.pip or pip.conf may not carry every package: the official index is used.
# The tool itself (lx04_flash.py) runs mtkclient as root through the macOS password dialog; USB
# access for the download-mode exploit fails with "[Errno 13] Access denied" otherwise.
set -euo pipefail
DIR="${1:-$HOME/LX04-tools}"
PY="${PYTHON:-python3}"
INDEX="${PIP_INDEX:-https://pypi.org/simple}"
mkdir -p "$DIR"
cd "$DIR"
if [[ ! -d mtkclient ]]; then
  git clone --depth 1 https://github.com/bkerler/mtkclient.git
fi
"$PY" -m venv venv
./venv/bin/pip install -q --index-url "$INDEX" --upgrade pip
./venv/bin/pip install -q --index-url "$INDEX" pyusb pycryptodome pycryptodomex colorama pyserial libusb-package \
  keystone-engine capstone unicorn
./venv/bin/pip uninstall -y -q mfusepy 2>/dev/null || true
LIB="$(./venv/bin/python -c 'import libusb_package; print(libusb_package.get_library_path())')"
mkdir -p lib
ln -sf "$LIB" lib/libusb-1.0.so
cat > mtk <<'EOF'
#!/bin/bash
# mtkclient with the libusb bundled in the venv.
HERE="$(cd "$(dirname "$0")" && pwd)"
export DYLD_FALLBACK_LIBRARY_PATH="$HERE/lib:${DYLD_FALLBACK_LIBRARY_PATH:-}"
exec "$HERE/venv/bin/python" "$HERE/mtkclient/mtk.py" "$@"
EOF
chmod +x mtk
./mtk -h >/dev/null 2>&1 || { echo "mtkclient does not start: run $DIR/mtk -h to see why"; exit 1; }
echo
echo "mtkclient is ready. Use it with the kit:"
echo "  export MTK_CMD=\"$DIR/mtk\""
echo "  python3 tools/lx04_flash.py doctor"
