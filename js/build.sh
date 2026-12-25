#!/bin/sh
# Builds js/wasm, the WebAssembly module and its JavaScript, from
# crates/chiff-wasm: js/build.sh [organ]. With "organ" the module holds the
# organ's stops, CC BY-SA 4.0. See README.md.
set -eu
cd "$(dirname "$0")/.."

# The tool has to be of the library's version.
version=$(sed -n '/^name = "wasm-bindgen"$/{n;s/version = "\(.*\)"/\1/p;}' Cargo.lock)
if [ "$(wasm-bindgen --version 2>/dev/null)" != "wasm-bindgen $version" ]; then
    echo "needs: cargo install wasm-bindgen-cli --locked --version $version" >&2
    exit 1
fi

target=wasm32-unknown-unknown
rustup target list --installed | grep -qx "$target" || rustup target add "$target"
# SIMD: up to twice as fast; in Chrome 91, Firefox 89 and Safari 16.4 and
# later.
RUSTFLAGS="-C target-feature=+simd128" \
    CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
    cargo build --release --locked --package chiff-wasm --target "$target" \
    ${1:+--features "$1"}
wasm-bindgen --target web --out-dir js/wasm --out-name chiff \
    --remove-name-section --remove-producers-section \
    "${CARGO_TARGET_DIR:-target}/$target/release/chiff_wasm.wasm"
