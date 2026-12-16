# Building

breve builds with the **GNU toolchain** (`x86_64-pc-windows-gnu`), pinned in `rust-toolchain.toml`. No MSVC.
Why `build.rs` does what it does is in [GNU toolchain and build.rs](../internals/toolchain.md).

```powershell
cargo run                  # then hold the left mouse button on a file and jiggle it side to side
cargo test <name>          # the tests for what you changed
cargo test -p breve-model  # just the rules, in seconds: no GPUI to build
scripts/check.ps1          # fmt, clippy, the full test suite and structure: the gates CI runs
```

A cold build of GPUI takes about 10 minutes in a fresh worktree.

On Linux, the port is under way: the whole app builds and its tests run, which is what CI's `linux` job
checks, and the [known gaps](../internals/known-gaps.md) list what is missing there. `rust-toolchain.toml`
names the Windows GNU channel, which rustup refuses there, so override it, and install what GPUI's Wayland and
X11 backends link against, and the lock screen's PAM:

```sh
sudo apt-get install libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libfontconfig-dev libfreetype-dev libpam0g-dev
RUSTUP_TOOLCHAIN=stable cargo test --workspace
RUSTUP_TOOLCHAIN=stable cargo run
```

The island hangs from a Wayland compositor with `wlr-layer-shell` (Sway, Hyprland, KDE, COSMIC). Elsewhere
(GNOME, an X session) it runs on X11, through XWayland on GNOME.

## What you need

- **rustup's `cargo` first on `PATH`.** A standalone Rust install (such as an MSVC one) ignores
  `rust-toolchain.toml`, and `build.rs` stops it.
- **A MinGW-w64 `gcc` on `PATH`** (e.g. `scoop install gcc`, or MSYS2). `build.rs` copies one import library
  from it and uses its `windres` for the icon.
- **`fxc.exe`** from the Windows SDK, which GPUI uses to compile its shaders. Set `GPUI_FXC_PATH` if it isn't
  found.

### No SDK, or no admin rights?

GPUI only needs `fxc.exe` and the `d3dcompiler_47.dll` beside it. `scripts/get-fxc.ps1` takes both from
Microsoft's SDK package on NuGet (no admin), checks their signatures, and sets `GPUI_FXC_PATH` for your user;
open a new terminal afterwards.

Or skip building altogether and download the exe CI builds; see [CI](ci.md).

## Debug and release

Use a release build (`cargo build --release`) to judge anything about focus or footprint. A debug build is a
console app, and the console window it opens takes foreground focus at launch. Release builds use the GUI
subsystem.

Nightlies ship the `dist` profile instead: release with whole-program LTO, one codegen unit and no symbols. It is
about 40% smaller and builds in twice the time, so `release` stays the quick build to try a change with;
`cargo build --profile dist` (into `target\dist`) builds what users get.

To build the installer too, build breve first, then `breve-setup.exe` around it:

```powershell
cargo build --release
$env:BREVE_SETUP_PAYLOAD = "$PWD\target\release\breve.exe"; cargo build --release -p breve-setup
```
