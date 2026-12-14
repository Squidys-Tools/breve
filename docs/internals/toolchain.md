# GNU toolchain and `build.rs`

breve builds with the GNU toolchain (`x86_64-pc-windows-gnu`), pinned in `rust-toolchain.toml`, never MSVC.
The binary imports `msvcrt.dll`, with no VCRUNTIME or MSVCP to install. How to set it up is in
[Building](../operations/building.md); this page is why `build.rs` looks the way it does.

- **One import library is copied, nothing else.** rustc's bundled MinGW ships only some of the Windows import
  libraries, and a GPUI dependency links `ktmw32`. `build.rs` asks the system MinGW-w64 `gcc` where `libktmw32.a`
  lives and copies that one file, so the build doesn't mix two MinGW runtimes.
- **Pointing rustc's linker at the system gcc does not work.** scoop's gcc has no `libgcc_eh.a`.
- **The icons are committed assets, linked as a `.res`.** `assets/app-icon` holds one `.ico` per style, written
  once by `cargo run -p breve-icon-gen` from the drawing code in `crates/model/src/app_icon.rs` (change the icon
  there, then run it again). `build.rs` slices the `.ico` files into a binary `.res`, and the same MinGW's
  `windres` turns it into an object linked into the exe, so no `.rc` script and no preprocessor are involved.
  Resource 1 is what Explorer shows for the exe and what GPUI's windows load: dark in a release, blue in any
  other build (`BREVE_RELEASE_VERSION` decides, and CI sets it for every step, so the gates and the exe agree).
  A release also carries its light icon as 2, which the tray icon, the Start shortcut and Installed apps name
  by id when it is chosen. Where the app draws the icon itself (the tray menu's header, the settings page's
  About), it decodes the committed PNGs. The resources are linked into every link, tests included, so a test
  can check the icon made it in. `build/res.rs` does this for `breve.exe` and `breve-setup.exe` both.
- **`breve-setup.exe` carries a manifest asking for `asInvoker`.** Without one, Windows takes an exe named like an
  installer for one that needs an administrator, and asks for one. It embeds the `breve.exe` named by
  `BREVE_SETUP_PAYLOAD` at build time, so it is built after breve, as CI does; without the variable it carries
  nothing and says so when run.
- **`build.rs` stops an MSVC build.** A standalone Rust install (such as an MSVC one) ignores
  `rust-toolchain.toml`; `build.rs` fails it rather than let it through without the icon.
- **GPUI needs `fxc.exe`** from the Windows SDK to compile its HLSL shaders. `GPUI_FXC_PATH` points it there.
