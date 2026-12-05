#!/usr/bin/env bash
# Build opencult-core for the browser into site/public/wasm (the deploy wizard loads it at runtime).
# Needs: rustup target add wasm32-unknown-unknown; cargo install wasm-bindgen-cli --version <same as crates/opencult-wasm>
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
cargo build -q -p opencult-wasm --target wasm32-unknown-unknown --profile wasm
rm -rf site/public/wasm
wasm-bindgen --target web --no-typescript --out-dir site/public/wasm target/wasm32-unknown-unknown/wasm/opencult_wasm.wasm
echo "Wrote site/public/wasm ($(du -h site/public/wasm/opencult_wasm_bg.wasm | cut -f1))"
