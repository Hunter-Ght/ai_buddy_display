#!/usr/bin/env bash
# Builds the macOS Apple Silicon .app and packages it into a .dmg.
#
# The DMG is created with `hdiutil` directly instead of Tauri's dmg bundler: the latter styles
# the Finder window through AppleScript, which fails without Automation permission
# ("Finder 遇到一个错误：发生权限违例 -10004") and leaves no DMG behind.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

export CMAKE_POLICY_VERSION_MINIMUM=3.5

TARGET="aarch64-apple-darwin"
BUNDLE_DIR="src-tauri/target/$TARGET/release/bundle"
PRODUCT="$(node -p "require('./src-tauri/tauri.conf.json').productName")"
VERSION="$(node -p "require('./src-tauri/tauri.conf.json').version")"
APP_PATH="$BUNDLE_DIR/macos/$PRODUCT.app"
DMG_DIR="$BUNDLE_DIR/dmg"
DMG_PATH="$DMG_DIR/${PRODUCT}_${VERSION}_aarch64.dmg"

echo "==> 1/4 Building React + Vite frontend..."
npm run build

echo "==> 2/4 Running Rust unit tests..."
(cd src-tauri && cargo test --lib)

echo "==> 3/4 Building macOS Apple Silicon .app..."
npx tauri build --target "$TARGET" --bundles app

echo "==> 4/4 Packaging .dmg with hdiutil..."
STAGING="$(mktemp -d -t note4-dmg)"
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
echo "✅ Build complete! Artifacts:"
ls -lh "$APP_PATH/Contents/MacOS" "$DMG_PATH"
