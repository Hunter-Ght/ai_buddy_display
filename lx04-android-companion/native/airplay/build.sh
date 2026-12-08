#!/usr/bin/env bash
# Builds the AirPlay engine (Shairport Sync + NQPTP, static armv7 musl) and
# drops it into lx04-android-companion/jniLibs/armeabi-v7a, where build_apk.sh
# packs it. Needs Docker (Docker Desktop or OrbStack) with arm/v7 emulation.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
OUT="$HERE/../../airplay/jniLibs/armeabi-v7a"
mkdir -p "$OUT"

docker ${DOCKER_CONTEXT:+--context "$DOCKER_CONTEXT"} build \
    --platform linux/arm/v7 \
    --output "type=local,dest=$OUT" \
    "$HERE"

ls -l "$OUT"
