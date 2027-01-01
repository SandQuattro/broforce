#!/usr/bin/env bash
set -euo pipefail

# Build broforce-rs for the browser (wasm32-unknown-unknown + wasm-bindgen + wasm-opt).
#
# Usage:
#   bash scripts/build_wasm.sh           # release + wasm-opt -Oz
#   bash scripts/build_wasm.sh --fast    # dev/unoptimized fast iteration build

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/web/dist"
FAST=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --fast)
      FAST=1
      shift
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

mkdir -p "$OUT/pkg" "$OUT/assets"

if [[ "$FAST" -eq 1 ]]; then
  cargo build --target wasm32-unknown-unknown
  WASM_IN="$ROOT/target/wasm32-unknown-unknown/debug/broforce-rs.wasm"
else
  cargo build --target wasm32-unknown-unknown --profile wasm-release
  WASM_IN="$ROOT/target/wasm32-unknown-unknown/wasm-release/broforce-rs.wasm"
fi

wasm-bindgen \
  --target web \
  --no-typescript \
  --out-dir "$OUT/pkg" \
  "$WASM_IN"

WASM_OUT="$OUT/pkg/broforce-rs_bg.wasm"
if [[ "$FAST" -eq 0 ]] && command -v wasm-opt >/dev/null 2>&1; then
  echo "Running wasm-opt -Oz..."
  wasm-opt -Oz \
    --enable-bulk-memory \
    --enable-nontrapping-float-to-int \
    --enable-sign-ext \
    --enable-mutable-globals \
    -o "$WASM_OUT.opt" "$WASM_OUT"
  mv "$WASM_OUT.opt" "$WASM_OUT"
fi

cp "$ROOT/web/index.html" "$ROOT/web/loader.js" "$OUT/"
rm -rf "$OUT/assets/shaders"
cp -R "$ROOT/assets/shaders" "$OUT/assets/shaders"

ls -lh "$WASM_OUT"
if command -v gzip >/dev/null 2>&1; then
  GZ_BYTES="$(gzip -c -9 "$WASM_OUT" | wc -c | tr -d ' ')"
  printf "gzip -9 size: %.2f MB\n" "$(awk "BEGIN {print $GZ_BYTES / 1048576}")"
fi
