# Vendored crates

Each is a crates.io release, copied whole and patched in over the registry's copy by `[patch.crates-io]` in
the root `Cargo.toml`. Every change from the release is marked with a `breve:` comment. Drop a crate from here
once an upstream release makes its change unnecessary.

- **gpui_renderer_d3d11 0.3.0** (Apache-2.0). GPUI 0.3 presents a window through a *non-topmost*
  DirectComposition target; 0.2 used the topmost one. A window carries at most one of each, and breve's glass
  (`src/backdrop/`) needs the non-topmost one so it draws under GPUI's content. Without the patch every
  compositor glass fails to start and breve falls back to window-wide acrylic with DWM's square-ish corners.
