#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

export CMAKE_POLICY_VERSION_MINIMUM=3.5

echo "==> 1/3 Building React + Vite frontend..."
npm run build

echo "==> 2/3 Running Rust unit tests..."
(cd src-tauri && cargo test --lib)

echo "==> 3/3 Packaging macOS Apple Silicon .app & .dmg..."
npx tauri build --target aarch64-apple-darwin --bundles app,dmg

echo ""
echo "✅ Build complete! Artifacts:"
find src-tauri/target/aarch64-apple-darwin/release/bundle -maxdepth 2 \( -name "*.dmg" -o -name "*.app" \) -print
