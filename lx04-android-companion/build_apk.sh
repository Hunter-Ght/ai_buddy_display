#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

SDK_ROOT="${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}"
BUILD_TOOLS="$SDK_ROOT/build-tools/34.0.0"
ANDROID_JAR="$SDK_ROOT/platforms/android-35/android.jar"

AAPT2="$BUILD_TOOLS/aapt2"
D8="$BUILD_TOOLS/d8"
ZIPALIGN="$BUILD_TOOLS/zipalign"
APKSIGNER="$BUILD_TOOLS/apksigner"
JAVAC="${JAVAC:-/usr/bin/javac}"
KEYTOOL="${KEYTOOL:-/usr/bin/keytool}"

KEYSTORE="$SCRIPT_DIR/lx04-release.keystore"
KEY_ALIAS="lx04companion"
# The signing password never lives in the repository: LX04_KEY_PASS from the environment, else
# from the git-ignored private/signing.env (made with a random password with a new keystore).
SIGNING_ENV="$REPO_ROOT/private/signing.env"
if [[ -z "${LX04_KEY_PASS:-}" && -f "$SIGNING_ENV" ]]; then
    # shellcheck disable=SC1090
    source "$SIGNING_ENV"
fi
if [[ -z "${LX04_KEY_PASS:-}" ]]; then
    if [[ -f "$KEYSTORE" ]]; then
        echo "ERROR: set LX04_KEY_PASS (or put it in $SIGNING_ENV) for $KEYSTORE" >&2
        exit 1
    fi
    mkdir -p "$(dirname "$SIGNING_ENV")"
    LX04_KEY_PASS="$(LC_ALL=C tr -dc 'A-Za-z0-9' </dev/urandom | head -c 24)"
    printf 'LX04_KEY_PASS=%s\n' "$LX04_KEY_PASS" > "$SIGNING_ENV"
    chmod 600 "$SIGNING_ENV"
fi
KEY_PASS="$LX04_KEY_PASS"

BUILD_DIR="$SCRIPT_DIR/build"
FINAL_APK="$BUILD_DIR/lx04-companion.apk"
TAURI_APK="$REPO_ROOT/zectrix-note4-companion/src-tauri/assets/apk/lx04-companion.apk"
AIRPLAY_APK="$BUILD_DIR/lx04-airplay.apk"
TAURI_AIRPLAY_APK="$REPO_ROOT/zectrix-note4-companion/src-tauri/assets/apk/lx04-airplay.apk"

for tool in "$AAPT2" "$D8" "$ZIPALIGN" "$APKSIGNER" "$JAVAC" "$KEYTOOL"; do
    if [[ ! -x "$tool" ]]; then
        echo "ERROR: Required tool not found or not executable: $tool" >&2
        exit 1
    fi
done

if [[ ! -f "$ANDROID_JAR" ]]; then
    echo "ERROR: Android platform JAR not found: $ANDROID_JAR" >&2
    exit 1
fi

echo "==> [1/7] Checking signing keystore..."
if [[ ! -f "$KEYSTORE" ]]; then
    "$KEYTOOL" -genkeypair -noprompt \
        -keystore "$KEYSTORE" \
        -storetype PKCS12 \
        -alias "$KEY_ALIAS" \
        -keyalg RSA \
        -keysize 2048 \
        -validity 10000 \
        -storepass "$KEY_PASS" \
        -keypass "$KEY_PASS" \
        -dname "CN=LX04 AI Companion, OU=DeskDisplay, O=LX04, L=Beijing, S=Beijing, C=CN"
    echo "    Generated keystore: $KEYSTORE"
else
    echo "    Using existing keystore: $KEYSTORE"
fi

# build_one NAME MODULE_DIR OUT_APK: one APK from MODULE_DIR (AndroidManifest.xml, src/, and
# optionally res/, assets/, jniLibs/), in $BUILD_DIR/NAME.
build_one() {
    local name="$1" module="$2" out_apk="$3"
    local work="$BUILD_DIR/$name"
    local gen="$work/gen" classes="$work/classes" dex="$work/dex"
    local unaligned="$work/app-unsigned-unaligned.apk" aligned="$work/app-unsigned-aligned.apk"
    mkdir -p "$gen" "$classes" "$dex"

    echo "==> [$name] Compiling & linking resources with aapt2..."
    local link_args=(-o "$unaligned" -I "$ANDROID_JAR" --manifest "$module/AndroidManifest.xml"
        --java "$gen" --min-sdk-version 24 --target-sdk-version 27 --auto-add-overlay)
    if [[ -d "$module/res" ]]; then
        "$AAPT2" compile --dir "$module/res" -o "$work/compiled_res.zip"
        link_args+=("$work/compiled_res.zip")
    fi
    if [[ -d "$module/assets" ]]; then
        link_args+=(-A "$module/assets")
    fi
    "$AAPT2" link "${link_args[@]}"

    echo "==> [$name] Compiling pure-Java sources with javac --release 8..."
    local sources=()
    while IFS= read -r -d '' file; do
        sources+=("$file")
    done < <(find "$module/src" "$gen" -name "*.java" -print0)
    "$JAVAC" --release 8 -encoding UTF-8 -Xlint:unchecked -Xlint:deprecation \
        -classpath "$ANDROID_JAR" -d "$classes" "${sources[@]}"

    echo "==> [$name] Dexing bytecode with d8 (--min-api 24)..."
    local class_files=()
    while IFS= read -r -d '' file; do
        class_files+=("$file")
    done < <(find "$classes" -name "*.class" -print0)
    "$D8" --release --min-api 24 --lib "$ANDROID_JAR" --output "$dex" "${class_files[@]}"

    echo "==> [$name] Packaging, zipaligning, and signing APK..."
    (cd "$dex" && zip -q -u "$unaligned" classes.dex)
    # Native executables (the AirPlay engine, see native/airplay): installed into nativeLibraryDir.
    if compgen -G "$module/jniLibs/armeabi-v7a/*.so" > /dev/null; then
        mkdir -p "$work/apkroot/lib/armeabi-v7a"
        cp "$module"/jniLibs/armeabi-v7a/*.so "$work/apkroot/lib/armeabi-v7a/"
        (cd "$work/apkroot" && zip -q -r -9 "$unaligned" lib)
    fi
    "$ZIPALIGN" -f -p 4 "$unaligned" "$aligned"
    "$APKSIGNER" sign \
        --ks "$KEYSTORE" \
        --ks-key-alias "$KEY_ALIAS" \
        --ks-pass "pass:$KEY_PASS" \
        --key-pass "pass:$KEY_PASS" \
        --v1-signing-enabled true \
        --v2-signing-enabled true \
        --v3-signing-enabled true \
        --out "$out_apk" \
        "$aligned"
    "$APKSIGNER" verify "$out_apk"
}

echo "==> Cleaning build workspace..."
rm -rf "$BUILD_DIR"
mkdir -p "$BUILD_DIR"

# The companion (screen) and the AirPlay receiver (its own package, so XiaoAi's 「退下」, which
# force-stops the app on screen, does not stop the music). Same key: they trust each other.
build_one companion "$SCRIPT_DIR" "$FINAL_APK"
build_one airplay "$SCRIPT_DIR/airplay" "$AIRPLAY_APK"

echo "==> Copying to Tauri assets..."
mkdir -p "$(dirname "$TAURI_APK")"
cp "$FINAL_APK" "$TAURI_APK"
cp "$AIRPLAY_APK" "$TAURI_AIRPLAY_APK"

APK_SIZE_BYTES="$(stat -f%z "$FINAL_APK")"
APK_SIZE_KB="$(( (APK_SIZE_BYTES + 1023) / 1024 ))"
echo ""
echo "BUILD SUCCEEDED!"
echo "  APK Path:  $FINAL_APK"
echo "  Tauri APK: $TAURI_APK"
echo "  AirPlay:   $AIRPLAY_APK"
echo "  APK Size:  ${APK_SIZE_BYTES} bytes (~${APK_SIZE_KB} KB)"
