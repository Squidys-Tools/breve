# Features and the island

How a feature (Now Playing, the HUDs, Glance, the kits, and whatever comes next) is wired into the
island, and every place a new one touches.

- **The island is the only view.** `Island` (`src/island/`) is the one GPUI view in the notch's window. Features
  are not entities of their own: a child entity's `notify` would redraw the window behind the island's back, and
  the island's springs, its window resize and its render count all hang off its own render. A feature is a plain
  state type the island owns (`island.kits`, `island.media`, `island.hud`, `island.glance`).
- **A feature keeps its own logic and never adds methods to `Island`.** Its rendering, timers and handlers are
  methods on its own types, taking what they need as arguments. What only the island knows (whether the feature
  is on screen, the mode) is passed in: `visible` for the kits, `now_playing::Shown` for Now Playing.
  `scripts/check-structure.ps1` fails any `impl Island` outside `src/island/` and `src/app.rs`.
- **One entry point per feature, and effects back.** Listeners and tasks a feature creates still run on the
  island (they need its `Context`), so each goes through the feature's entry point in
  `src/island/open_view.rs` (`update_kits`, `update_media`, `update_hud`, `update_glances`). The entry
  point works out what the feature may need to know, hands it its own state, and applies the small `Effect`
  enum it returns: clear the press, refit the open notch, show a glance. The `match` names every variant, so a
  new effect is a compile error until the island handles it. A listener that changes only the feature's own
  state may reach it through its field directly.

## Adding a feature

A small feature that is switched on and off by itself and shows as a tile on the Kits page is a
[kit](kits.md), which has a shorter list. Otherwise, walk every entry; say in the PR which applied.

1. **Rules** in `crates/model`, with their tests (`cargo test -p breve-model`). No clock reads: take `now`.
2. **Glue** for the Win32 or WinRT source on a thread of its own, sending plain events over an `async_channel`
   (`app::forward`), in `src/win32/` or the feature's folder. Callers reach it as `crate::os::…`, so give it a
   twin in `src/linux/` with the same signatures (see below).
3. **State and view** in the feature's own module, with its entry point and `Effect` in `open_view.rs`.
4. **Room on screen.** A page of the open notch is a `model::pager::Page` and an arm of `size_for` and `open_content`; a
   peek is a branch of `peek_content`.
5. **Redraws.** A clock or a moving bar books its next redraw from its render with a `Booking`
   (`src/booking.rs`), which keeps one timer however often the render runs, and redraws only while the
   feature shows. Check the idle with `scripts/count-renders.ps1`.
6. **A switch to turn it off.** A `Setting` variant (`src/settings/mod.rs`) reaches `--do set` and the
   settings page (an arm in `Setting::section` and `description`); a `BREVE_NO_*` field in `src/config.rs` and a row in
   [Running](../operations/running.md), and the live checks that click the open notch turn it off.
7. **Docs**: a section in `docs/user/`, and an internals page only for a decision the code can't show.

## One OS layer, two platforms

Shared code never names `win32` or `linux`: `main.rs` mounts `src/win32/` or `src/linux/` as `os`, and a
module that is native on one side (the tray icon thread, `backdrop`, `autostart`, `install`, `migrate`, the
media session) gets a twin mounted by `#[path]` under the same name. A twin keeps the Windows signatures so the
shared code compiles unchanged; `os::HWND` and `os::Result` are the only types that differ. Until a Linux
feature is written, its twin answers as a machine without that hardware or service would (no battery, no
media session, no hotkey), never with a panic, so the rest of the app runs.
