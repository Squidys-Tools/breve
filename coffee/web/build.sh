#!/bin/sh
# Build the page into coffee/target/page. Serve that folder with any web server to open it.
set -eu
CDPATH= cd "$(dirname "$0")/.."
cargo build --release --locked -p breve-web --target wasm32-wasip1
target=$(cargo metadata --format-version 1 --locked --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')
framework=$(cargo metadata --format-version 1 --locked |
    grep -o '"manifest_path":"[^"]*/crates/coffee/Cargo.toml"' | sed 's/.*:"\(.*\)\/crates.*/\1/')
mkdir -p "$target/page"
cp "$framework"/web/*.js "$target/page/"
cp web/index.html web/wasi.js "$target/page/"
cp "$target/wasm32-wasip1/release/breve_web.wasm" "$target/page/app.wasm"
echo "Built $target/page"
