#!/usr/bin/env bash
# Builds the note4-link ESP32-S3 firmware (both OTA app image for dual-boot and merged 0x0 image)
# and copies the artifacts into zectrix-note4-companion/src-tauri/assets/firmware/.
set -euo pipefail

FW_DIR="$(cd "$(dirname "$0")/.." && pwd)"
OUT_DIR="$FW_DIR/../zectrix-note4-companion/src-tauri/assets/firmware"

if ! command -v idf.py >/dev/null 2>&1; then
  echo "❌ ESP-IDF (idf.py) 未激活。请先安装 ESP-IDF v5.4+ 并运行："
  echo "   source ~/esp/esp-idf/export.sh"
  exit 1
fi

cd "$FW_DIR"
idf.py set-target esp32s3
idf.py build

mkdir -p "$OUT_DIR"
cp build/note4_link.bin "$OUT_DIR/note4-link-app.bin"

# Also generate a merged 0x0 image for single-OS full flashing
python3 -m esptool --chip esp32s3 merge_bin \
  -o "$OUT_DIR/note4-link-merged-0x0.bin" \
  --flash_mode dio --flash_freq 80m --flash_size 16MB \
  0x0 build/bootloader/bootloader.bin \
  0x8000 build/partition_table/partition-table.bin \
  0xf000 build/ota_data_initial.bin \
  0x20000 build/note4_link.bin

shasum -a 256 "$OUT_DIR/note4-link-app.bin" "$OUT_DIR/note4-link-merged-0x0.bin" > "$OUT_DIR/SHA256SUMS.txt"

echo "✅ Firmware built and copied to $OUT_DIR:"
ls -lh "$OUT_DIR"
