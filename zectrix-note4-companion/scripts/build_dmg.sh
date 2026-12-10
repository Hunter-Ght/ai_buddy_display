#!/usr/bin/env bash
# Builds the Xiaomi XiaoAi LX04 Android APK + macOS Apple Silicon .app + .dmg installer.
# Bundles `adb` and `lx04-companion.apk` right inside `.app/Contents/Resources` so neither
# you nor a gifted friend ever needs Homebrew, Android Studio, or Terminal commands!
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
REPO_ROOT="$(cd "$ROOT_DIR/.." && pwd)"
cd "$ROOT_DIR"

export CMAKE_POLICY_VERSION_MINIMUM=3.5

TARGET="aarch64-apple-darwin"
BUNDLE_DIR="src-tauri/target/$TARGET/release/bundle"
PRODUCT="$(node -p "require('./src-tauri/tauri.conf.json').productName")"
VERSION="$(node -p "require('./src-tauri/tauri.conf.json').version")"
APP_PATH="$BUNDLE_DIR/macos/$PRODUCT.app"
DMG_DIR="$BUNDLE_DIR/dmg"
# EDITION=<name> builds a gift edition from the git-ignored private/editions/<name>/edition.env
# (see src-tauri/src/edition.rs); default: general. The file sets, in shell syntax:
#   GIFT_TITLE="致 某某"           card title
#   MUSIC_FILE=song_15s.mp3        15 s opening music, next to edition.env
#   MUSIC_TITLE="歌名"  MUSIC_SUBTITLE="一行说明"  DMG_SUFFIX="_某某定制版"
EDITION="${EDITION:-general}"
CARGO_FEATURES=()
DMG_SUFFIX=""
if [[ "$EDITION" != "general" ]]; then
  EDITION_DIR="$REPO_ROOT/private/editions/$EDITION"
  if [[ ! -f "$EDITION_DIR/edition.env" ]]; then
    echo "❌ Unknown EDITION: $EDITION (no $EDITION_DIR/edition.env)"; exit 1
  fi
  # shellcheck disable=SC1091
  source "$EDITION_DIR/edition.env"
  export GIFT_EDITION_ID="$EDITION"
  export GIFT_EDITION_TITLE="$GIFT_TITLE"
  export GIFT_EDITION_MUSIC_FILE="$EDITION_DIR/$MUSIC_FILE"
  export GIFT_EDITION_MUSIC_TITLE="$MUSIC_TITLE"
  export GIFT_EDITION_MUSIC_SUBTITLE="${MUSIC_SUBTITLE:-}"
  export VITE_GIFT_TITLE="$GIFT_TITLE"
  [[ -f "$GIFT_EDITION_MUSIC_FILE" ]] || { echo "❌ Missing $GIFT_EDITION_MUSIC_FILE"; exit 1; }
  CARGO_FEATURES=(--features gift-edition)
  DMG_SUFFIX="${DMG_SUFFIX:-_$EDITION}"
fi
echo "==> Edition: $EDITION"
DMG_PATH="$DMG_DIR/${PRODUCT}_${VERSION}_aarch64${DMG_SUFFIX}.dmg"

echo "==> 1/6 Ensuring signed LX04 Android Companion APK is up to date..."
if [[ -x "$REPO_ROOT/lx04-android-companion/build_apk.sh" ]]; then
  bash "$REPO_ROOT/lx04-android-companion/build_apk.sh"
fi
if [[ ! -f "$ROOT_DIR/src-tauri/assets/apk/lx04-companion.apk" ]]; then
  echo "❌ Missing bundled src-tauri/assets/apk/lx04-companion.apk"
  exit 1
fi

echo "==> 2/6 Bundling portable macOS adb binary..."
mkdir -p "$ROOT_DIR/src-tauri/assets/bin"
if [[ ! -x "$ROOT_DIR/src-tauri/assets/bin/adb" ]]; then
  for cand in \
    "$HOME/Library/Android/sdk/platform-tools/adb" \
    "/opt/homebrew/bin/adb" \
    "/usr/local/bin/adb" \
    "$(command -v adb 2>/dev/null || true)"; do
    if [[ -n "$cand" && -x "$cand" ]]; then
      cp "$cand" "$ROOT_DIR/src-tauri/assets/bin/adb"
      chmod +x "$ROOT_DIR/src-tauri/assets/bin/adb"
      break
    fi
  done
fi
if [[ ! -x "$ROOT_DIR/src-tauri/assets/bin/adb" ]]; then
  echo "⚠️  adb not found locally; .app will fall back to system adb at runtime."
else
  ls -lh "$ROOT_DIR/src-tauri/assets/bin/adb"
fi

echo "==> 3/6 Building React + Vite frontend..."
npm run build

echo "==> 4/6 Running Rust unit tests..."
(cd src-tauri && cargo test --lib ${CARGO_FEATURES[@]+"${CARGO_FEATURES[@]}"})

echo "==> 5/6 Building macOS Apple Silicon .app..."
npx tauri build --target "$TARGET" --bundles app ${CARGO_FEATURES[@]+"${CARGO_FEATURES[@]}"}

echo "==> 6/6 Packaging .dmg (dmgbuild: small window, arrow to Applications)..."
# dmgbuild writes the Finder layout itself (no AppleScript, no Finder window); it lives in a
# private venv. The background comes from scripts/dmg_background.py (committed PNGs).
DMGBUILD_VENV="${DMGBUILD_VENV:-$HOME/.cache/lx04-dmgbuild}"
if [[ ! -x "$DMGBUILD_VENV/bin/dmgbuild" ]]; then
  python3 -m venv "$DMGBUILD_VENV"
  "$DMGBUILD_VENV/bin/pip" install -q --index-url https://pypi.org/simple dmgbuild
fi
STAGING="$(mktemp -d -t lx04-dmg)"
trap 'rm -rf "$STAGING"' EXIT
tiffutil -cathidpicheck src-tauri/dmg/background.png src-tauri/dmg/background@2x.png \
  -out "$STAGING/background.tiff" >/dev/null
mkdir -p "$DMG_DIR"
rm -f "$DMG_PATH"
"$DMGBUILD_VENV/bin/dmgbuild" -s scripts/dmg_settings.py \
  -D app="$APP_PATH" -D background="$STAGING/background.tiff" \
  "$PRODUCT" "$DMG_PATH" >/dev/null
hdiutil verify "$DMG_PATH" >/dev/null

echo ""
echo "✅ Build complete! Artifacts:"
ls -lh "$APP_PATH/Contents/MacOS" "$DMG_PATH"
