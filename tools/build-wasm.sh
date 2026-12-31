#!/bin/sh
# Builds the browser module. Needs: rustup target add wasm32-unknown-unknown
set -e
cd "$(dirname "$0")/../core"
RUSTFLAGS="-C target-feature=+simd128" cargo rustc --release --lib --target wasm32-unknown-unknown --crate-type cdylib
cp target/wasm32-unknown-unknown/release/loudness.wasm ../src/loudness.wasm
ls -l ../src/loudness.wasm
