#!/bin/sh
# Fetch Coffee into coffee/framework, and let its browser half compile on Linux too. Run it once before building anything.
set -eu
CDPATH= cd "$(dirname "$0")"
revision=aaa750de782430a1e07223aa09017a735509c83c
rm -rf framework
git -c advice.detachedHead=false clone --quiet https://github.com/Cafekery/Coffee framework
git -C framework checkout --quiet "$revision"
# Coffee picks that half by `target_arch = "wasm32"`. Linux takes it as well, and links the functions a page would
# have given it from breve-linux, under names of their own.
find framework/crates/coffee -name '*.rs' -exec perl -0pi -e \
    's/target_arch = "wasm32"/any(target_arch = "wasm32", target_os = "linux")/g' {} +
perl -0pi -e '
    s/#\[link\(wasm_import_module = "coffee"\)\]/#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "coffee"))]/;
    s{(mod raw \{.*?\n\})}{$1 =~ s{pub fn (\w+)\(}{#[cfg_attr(target_os = "linux", link_name = "coffee_host_$1")]\n        pub fn $1(}gr}se;
' framework/crates/coffee/src/sys/web.rs
# Its crates take their version from a workspace that Cargo mixes up with breve's, which it lies inside.
find framework/crates -name Cargo.toml -exec perl -pi -e '
    s/^version\.workspace = true/version = "0.1.3"/;
    s/^edition\.workspace = true/edition = "2024"/;
    s/^license-file\.workspace = true/license-file = "..\/..\/LICENSE"/;
' {} +
echo "Coffee is ready in coffee/framework"
