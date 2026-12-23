# breve's GPUI

breve builds GPUI from [a fork](https://github.com/squidys-tools/gpui) of
[zed-industries/gpui](https://github.com/zed-industries/gpui). `[patch.crates-io]` in the root `Cargo.toml` takes every
GPUI crate from one commit of it. The fork's `breve` branch is an upstream commit, now the 0.3.0 release, with breve's
own commits on top; `git log v0.3.0..breve` there lists them (the tag is upstream's). Each says what it is for,
and starts with "For breve only" if another app would not want it. In the code a change is marked with a `breve:`
comment.

It is a fork and not a folder here because CI rebuilds what is in this repository on every run but caches a git
dependency, and because git carries the changes to a new GPUI, where a copied folder has them made again by hand.

## Changing it

1. Commit to a branch of the fork that starts at `breve`, and push it. One change is one commit, so it can be dropped
   by itself once upstream has it.
2. Put the commit's full hash in every `rev` under `[patch.crates-io]` and run `cargo check`, which updates
   `Cargo.lock`. Crates at different commits are different crates to Cargo, and their types don't match. To try a
   change before it is pushed, point the entries at the clone with `path = "../gpui/crates/gpui"` and so on.
3. When the breve PR merges, move the fork's `breve` branch up to that commit.

A commit that some breve commit pins must stay on a branch or a tag of the fork, or GitHub may delete it and that breve
no longer builds. So `breve` is kept under another name, such as `breve-0.3.0`, before it is rebased.

## Updating GPUI

Keep the old branch, `git rebase --onto <new upstream commit> <old upstream commit> breve`, drop each commit upstream
has made unnecessary, and run the live checks on both systems.

## What breve needs from it

- **A topmost target on Windows.** GPUI 0.3 presents a window through a *non-topmost* DirectComposition target; 0.2
  used the topmost one. A window carries at most one of each, and breve's glass (`src/backdrop/`) needs the
  non-topmost one so it draws under GPUI's content. Without the patch every compositor glass fails to start and breve
  falls back to window-wide acrylic with DWM's square-ish corners.
- **Small windows that hold little graphics memory.** Texture atlases are 512 pixels square rather than 1024: each
  window has its own, and breve's are small. On Linux a window starts with 128 KB of instance data rather than 2 MB.
- **Frames only when asked for.** On Windows the release invalidates every window at every refresh of the display, shown
  or hidden, for as long as the app runs: 150 to 260 wakes a second and 1 to 2% of a core for breve at idle. In the
  patch a window asks for its next frame (`FrameDemand`, through GPUI's own `schedule_frame` and `frame_waker`, as its
  Wayland platform does), and the frame thread sleeps until one does or the graphics device is lost (`RemovedEvent`).
  The first frame after a rest doesn't wait for the next refresh. What leaned on the constant invalidation asks for
  itself: a touchpad gesture until it ends, a draw refused in the middle of another, and a window whose place, region
  or visibility changed, since a hidden one can't be invalidated. A window's region is validated before its draw, so a
  frame asked for during the draw isn't lost. On X11 the release refreshes a shown window 60 times a second; the patch
  rests the loop a quarter of a second after the last frame (`REST_AFTER`), until the window wants another.
- **Windows that share what their device has built.** The release compiles its shaders and pipelines again for each
  window. The patch keeps them with the device (`SharedShaders` on Windows, `SharedPipelines` on Linux).
- **Layer surfaces that resize without a jump.** Resizing one commits its new size at once, with the old buffer still
  attached; a compositor places the surface by the size it asked for, so for a frame the old buffer shows at the left
  of the new, wider box, and the centred notch jumps left as it grows. The patch sends the size out with the first
  buffer drawn at it (`resize_drawable`), and holds back an input region's commit until then (`awaiting_buffer`).
  breve's `os::move_window` then calls `Window::bounds_changed`, which the resize callback can't do from inside a
  window update.
- **Windows that outlive their display.** When a display goes away the compositor closes the layer surfaces on it, and
  GPUI closes their windows too, so unplugging the notch's display ended breve. The patch gives the surface a new layer
  role instead (`show_layer_again`), on whichever output the compositor picks, or once there is one again
  (`outputs_changed`).
- **Moving a layer surface.** GPUI can't move one once it is up, nor drag one, nor drag an override-redirect X11
  window. The patch adds `layer_move`, and `start_window_move` follows the pointer for both. A layer surface that may
  be past the edge of its output doesn't wait for frame callbacks. A turned output's size is given turned.
  `layer_move::display_names` tells which output each display is, since GPUI's own bounds know only whole scales.
- **Scaled displays.** A size a compositor sent before a resize no longer undoes it, and no size falls below one
  logical pixel: that is a protocol error, and it ended breve at launch on any display scaled above 100%.
- **The keyboard for a layer surface.** `layer_keyboard` changes whether one may have it once it is up. A layer surface
  that takes no keys takes them while a grabbing popup of its own is open, and passes them to it; before that Sway sent
  a menu's keys to the app behind. It lets go only after the popup is destroyed, since no focus moves while a grab
  lasts. One that has the keyboard already passes the keys on too, and has them back after. A grab lets clicks through
  to the app's own windows, so a press on one of them closes the popup.
- **A hidden pointer on Linux.** GPUI's `CursorStyle` has no hidden style. With `hide_pointer` set, a pointer entering
  a window gets no cursor image and the window's style is ignored, on Wayland and X11. Magnify uses it over its veil.
- **Glass on controls.** Both renderers draw a lens over what is under it, asked for with a marker quad
  ([Glass](glass.md#controls-glass-inside-gpuis-own-window)). `tests/control_glass.rs` holds the two to the same picture.
  On a surface that can't be copied from (some OpenGL drivers) only its tint and rim show.
