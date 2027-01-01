#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

echo "==> Building vellum-web (wasm32-unknown-unknown --release)..."
cargo build --release --target wasm32-unknown-unknown

rm -rf dist
mkdir -p dist/pkg_tmp

echo "==> Running wasm-bindgen..."
wasm-bindgen \
  --target web \
  --out-dir dist/pkg_tmp \
  --no-typescript \
  target/wasm32-unknown-unknown/release/vellum_web.wasm

WASM_FILE="dist/pkg_tmp/vellum_web_bg.wasm"
RAW_BEFORE="$(stat -c%s "$WASM_FILE" 2>/dev/null || stat -f%z "$WASM_FILE")"

if command -v wasm-opt >/dev/null 2>&1; then
  echo "==> Optimizing WASM with wasm-opt ($(wasm-opt --version))..."
  wasm-opt -Oz \
    --strip-debug \
    --strip-producers \
    --enable-bulk-memory \
    --enable-nontrapping-float-to-int \
    --enable-sign-ext \
    --enable-mutable-globals \
    --enable-reference-types \
    "$WASM_FILE" -o "${WASM_FILE}.opt"
  mv "${WASM_FILE}.opt" "$WASM_FILE"
  RAW_AFTER="$(stat -c%s "$WASM_FILE" 2>/dev/null || stat -f%z "$WASM_FILE")"
  echo "    wasm-opt: ${RAW_BEFORE} B -> ${RAW_AFTER} B"
elif [[ "${REQUIRE_WASM_OPT:-0}" == "1" ]]; then
  echo "error: wasm-opt not found in PATH and REQUIRE_WASM_OPT=1" >&2
  exit 1
else
  echo "==> Note: wasm-opt not in PATH; skipping binaryen optimization pass."
fi

HASH="$(sha256sum "$WASM_FILE" dist/pkg_tmp/vellum_web.js | sha256sum | cut -c1-12)"
mkdir -p "dist/pkg/${HASH}"
mv dist/pkg_tmp/* "dist/pkg/${HASH}/"
rmdir dist/pkg_tmp

sed "s|./pkg/vellum_web.js|./pkg/${HASH}/vellum_web.js|g" index.html > dist/index.html
cp _headers dist/_headers

echo "==> Build complete (asset hash: ${HASH}):"
ls -lh dist/index.html "dist/pkg/${HASH}/"
