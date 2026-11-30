#!/usr/bin/env bash
# Builds BOTH independent DMGs back-to-back:
#   1. NOTE4 AI 伴侣_1.0.0_aarch64.dmg        (Version A: Stock, zero firmware modification)
#   2. NOTE4 AI 伴侣 Direct_1.0.0_aarch64.dmg (Version B: Stock + BLE/USB-C + Firmware & Dual-OS Toolbox)
set -euo pipefail

SCRIPTS_DIR="$(cd "$(dirname "$0")" && pwd)"

echo "=========================================="
echo " Building Version A: Stock Edition"
echo "=========================================="
"$SCRIPTS_DIR/build_dmg.sh"

echo ""
echo "=========================================="
echo " Building Version B: Direct Edition"
echo "=========================================="
"$SCRIPTS_DIR/build_direct_dmg.sh"

echo ""
echo "🎉 Both independent DMGs are ready:"
ls -lh "$SCRIPTS_DIR/../src-tauri/target/aarch64-apple-darwin/release/bundle/dmg/"*.dmg
