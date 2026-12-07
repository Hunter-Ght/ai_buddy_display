#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

SDK_ROOT="${ANDROID_SDK_ROOT:-/Users/me/Library/Android/sdk}"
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
KEY_PASS="<redacted>"

BUILD_DIR="$SCRIPT_DIR/build"
GEN_DIR="$BUILD_DIR/gen"
CLASSES_DIR="$BUILD_DIR/classes"
DEX_DIR="$BUILD_DIR/dex"
FINAL_APK="$BUILD_DIR/lx04-companion.apk"
TAURI_APK="$REPO_ROOT/zectrix-note4-companion/src-tauri/assets/apk/lx04-companion.apk"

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

echo "==> [2/7] Cleaning build workspace..."
rm -rf "$BUILD_DIR"
mkdir -p "$GEN_DIR" "$CLASSES_DIR" "$DEX_DIR"

echo "==> [3/7] Compiling & linking resources with aapt2..."
"$AAPT2" compile --dir "$SCRIPT_DIR/res" -o "$BUILD_DIR/compiled_res.zip"
"$AAPT2" link \
    -o "$BUILD_DIR/app-unsigned-unaligned.apk" \
    -I "$ANDROID_JAR" \
    --manifest "$SCRIPT_DIR/AndroidManifest.xml" \
    --java "$GEN_DIR" \
    --min-sdk-version 24 \
    --target-sdk-version 27 \
    --version-code 10 \
    --version-name 2.6.0 \
    --auto-add-overlay \
    -A "$SCRIPT_DIR/assets" \
    "$BUILD_DIR/compiled_res.zip"

echo "==> [4/7] Compiling pure-Java sources with javac --release 8..."
JAVA_SOURCES=()
while IFS= read -r -d '' file; do
    JAVA_SOURCES+=("$file")
done < <(find "$SCRIPT_DIR/src" "$GEN_DIR" -name "*.java" -print0)

"$JAVAC" \
    --release 8 \
    -encoding UTF-8 \
    -Xlint:unchecked \
    -Xlint:deprecation \
    -classpath "$ANDROID_JAR" \
    -d "$CLASSES_DIR" \
    "${JAVA_SOURCES[@]}"

echo "==> [5/7] Dexing bytecode with d8 (--min-api 24)..."
CLASS_FILES=()
while IFS= read -r -d '' file; do
    CLASS_FILES+=("$file")
done < <(find "$CLASSES_DIR" -name "*.class" -print0)

"$D8" \
    --release \
    --min-api 24 \
    --lib "$ANDROID_JAR" \
    --output "$DEX_DIR" \
    "${CLASS_FILES[@]}"

echo "==> [6/7] Packaging, zipaligning, and signing APK..."
(cd "$DEX_DIR" && zip -q -u "$BUILD_DIR/app-unsigned-unaligned.apk" classes.dex)
# Native executables (the AirPlay engine, see native/airplay): installed into nativeLibraryDir.
if compgen -G "$SCRIPT_DIR/jniLibs/armeabi-v7a/*.so" > /dev/null; then
    mkdir -p "$BUILD_DIR/apkroot/lib/armeabi-v7a"
    cp "$SCRIPT_DIR"/jniLibs/armeabi-v7a/*.so "$BUILD_DIR/apkroot/lib/armeabi-v7a/"
    (cd "$BUILD_DIR/apkroot" && zip -q -r -9 "$BUILD_DIR/app-unsigned-unaligned.apk" lib)
fi
"$ZIPALIGN" -f -p 4 "$BUILD_DIR/app-unsigned-unaligned.apk" "$BUILD_DIR/app-unsigned-aligned.apk"
"$APKSIGNER" sign \
    --ks "$KEYSTORE" \
    --ks-key-alias "$KEY_ALIAS" \
    --ks-pass "pass:$KEY_PASS" \
    --key-pass "pass:$KEY_PASS" \
    --v1-signing-enabled true \
    --v2-signing-enabled true \
    --v3-signing-enabled true \
    --out "$FINAL_APK" \
    "$BUILD_DIR/app-unsigned-aligned.apk"

echo "==> [7/7] Verifying APK & copying to Tauri assets..."
"$APKSIGNER" verify --verbose "$FINAL_APK"

mkdir -p "$(dirname "$TAURI_APK")"
cp "$FINAL_APK" "$TAURI_APK"

APK_SIZE_BYTES="$(stat -f%z "$FINAL_APK")"
APK_SIZE_KB="$(( (APK_SIZE_BYTES + 1023) / 1024 ))"
echo ""
echo "BUILD SUCCEEDED!"
echo "  APK Path:  $FINAL_APK"
echo "  Tauri APK: $TAURI_APK"
echo "  APK Size:  ${APK_SIZE_BYTES} bytes (~${APK_SIZE_KB} KB)"
