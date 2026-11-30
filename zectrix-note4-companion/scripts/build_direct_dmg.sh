#!/usr/bin/env bash
# Builds the personal Direct Edition macOS Apple Silicon .app & .dmg:
#   - Includes 100% of Stock Edition (Wi-Fi LAN, 24 themes, Gallery, Gift Cards, Cindy/Codex/Claude/Antigravity)
#   - Adds BLE 5.0 + USB-C Direct Link + Dual-OTA Firmware Backup/Flash/Restore Toolbox
#   - Uses its own productName, Bundle ID, and settings dir so it coexists cleanly with Stock Edition.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

export CMAKE_POLICY_VERSION_MINIMUM=3.5

TARGET="aarch64-apple-darwin"
BUNDLE_DIR="src-tauri/target/$TARGET/release/bundle"
PRODUCT="$(node -p "require('./src-tauri/tauri.direct.conf.json').productName")"
VERSION="$(node -p "require('./src-tauri/tauri.conf.json').version")"
APP_PATH="$BUNDLE_DIR/macos/$PRODUCT.app"
DMG_DIR="$BUNDLE_DIR/dmg"
DMG_PATH="$DMG_DIR/${PRODUCT}_${VERSION}_aarch64.dmg"

echo "==> 1/5 Building React + Vite frontend..."
npm run build

echo "==> 2/5 Running Rust unit tests (direct-firmware)..."
(cd src-tauri && cargo test --lib --features direct-firmware)

echo "==> 3/5 Building macOS Apple Silicon Direct .app..."
npx tauri build \
  --config src-tauri/tauri.direct.conf.json \
  --features direct-firmware \
  --target "$TARGET" \
  --bundles app

echo "==> 4/5 Injecting macOS Bluetooth usage description & re-signing Direct .app..."
INFO_PLIST="$APP_PATH/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Delete :NSBluetoothAlwaysUsageDescription" "$INFO_PLIST" 2>/dev/null || true
/usr/libexec/PlistBuddy -c "Add :NSBluetoothAlwaysUsageDescription string 'NOTE4 AI 伴侣 Direct 需要蓝牙权限以通过 BLE 5.0 无线连接你的 ZECTRIX NOTE4 墨水屏。'" "$INFO_PLIST"
/usr/libexec/PlistBuddy -c "Delete :NSBluetoothPeripheralUsageDescription" "$INFO_PLIST" 2>/dev/null || true
/usr/libexec/PlistBuddy -c "Add :NSBluetoothPeripheralUsageDescription string 'NOTE4 AI 伴侣 Direct 需要蓝牙权限以无线推送墨水屏画面与接收按键事件。'" "$INFO_PLIST"
codesign --force --deep --sign - "$APP_PATH"

echo "==> 5/5 Packaging Direct .dmg with hdiutil..."
STAGING="$(mktemp -d -t note4-direct-dmg)"
trap 'rm -rf "$STAGING"' EXIT
cp -R "$APP_PATH" "$STAGING/"
ln -s /Applications "$STAGING/Applications"
mkdir -p "$DMG_DIR"
rm -f "$DMG_PATH"
hdiutil create \
  -volname "$PRODUCT" \
  -srcfolder "$STAGING" \
  -fs HFS+ \
  -format UDZO \
  -imagekey zlib-level=9 \
  -ov \
  "$DMG_PATH" >/dev/null
hdiutil verify "$DMG_PATH" >/dev/null

echo ""
echo "✅ Direct Edition build complete! Artifacts:"
ls -lh "$APP_PATH/Contents/MacOS" "$DMG_PATH"
