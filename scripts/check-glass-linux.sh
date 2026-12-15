#!/usr/bin/env bash
# The Linux glass crate's tests with everything they need present: software Vulkan (llvmpipe) for
# the shader and Xvfb for the X11 screen read. A missing GPU or display fails instead of skipping.
#
# Usage: scripts/check-glass-linux.sh
# Needs: mesa-vulkan-drivers, xvfb and libxcb1-dev (apt install mesa-vulkan-drivers xvfb libxcb1-dev).

set -euo pipefail
cd "$(dirname "$0")/.."

# rust-toolchain.toml names the Windows GNU channel, which rustup refuses on Linux.
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-stable}"
export BREVE_LIVE_TESTS=1
xvfb-run -a cargo test -p breve-glass --locked
