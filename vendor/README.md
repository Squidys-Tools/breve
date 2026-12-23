# Vendored crates

Each is a crates.io release, copied whole and patched in over the registry's copy by `[patch.crates-io]` in
the root `Cargo.toml`. Every change from the release is marked with a `breve:` comment. Drop a crate from here
once an upstream release makes its change unnecessary.

- **gpui_renderer_d3d11 0.3.0** (Apache-2.0). GPUI 0.3 presents a window through a *non-topmost*
  DirectComposition target; 0.2 used the topmost one. A window carries at most one of each, and breve's glass
  (`src/backdrop/`) needs the non-topmost one so it draws under GPUI's content. Without the patch every
  compositor glass fails to start and breve falls back to window-wide acrylic with DWM's square-ish corners.
  Its texture atlases are also 512 pixels square rather than 1024: each window has its own, and breve's are small.
  Windows share the shaders their device has made (`SharedShaders`), and `DeviceMonitor` has an event Windows signals
  when the device is lost, which gpui_platform_windows waits on.
- **gpui_platform_windows 0.3.0** (Apache-2.0). The release invalidates every window at every refresh of the display,
  shown or hidden, for as long as the app runs: 150 to 260 wakes a second and 1 to 2% of a core for breve at idle. In
  the patch a window asks for its next frame (`FrameDemand`, through GPUI's own `schedule_frame` and `frame_waker`, as
  its Wayland platform does), and the frame thread sleeps until one does or the graphics device is lost. The first
  frame after a rest doesn't wait for the next refresh. What leaned on the constant invalidation asks for itself:
  a touchpad gesture until it ends, a draw refused in the middle of another, and a window whose place, region or
  visibility changed, since a hidden one can't be invalidated. A window's region is validated before its draw, so a
  frame asked for during the draw isn't lost.
- **gpui_renderer_wgpu 0.3.0** (Apache-2.0). Linux's renderer, with the same 512-pixel atlases, and 128 KB
  rather than 2 MB of instance data for each window to start with. Windows share the pipelines their device has built
  (`SharedPipelines`); the release compiles all of them again for each window. Its benchmark is left out.
- **gpui_platform_linux 0.3.0** (Apache-2.0). Resizing a layer surface commits its new size at once, with the
  old buffer still attached; a compositor places the surface by the size it asked for, so for a frame the old
  buffer shows at the left of the new, wider box, and the centred notch jumps left as it grows. The patch sends
  the size out with the first buffer drawn at it (`resize_drawable`), and holds back an input region's commit
  until then (`awaiting_buffer`). breve's `os::move_window` then calls `Window::bounds_changed`, which the resize
  callback can't do from inside a window update.
  When a display goes away the compositor closes the layer surfaces on it, and the release closes their windows
  too, so unplugging the notch's display ended breve. The patch gives the surface a new layer role instead
  (`show_layer_again`), on whichever output the compositor picks, or once there is one again (`outputs_changed`).
  GPUI can't move a layer surface once it is up, nor drag one, nor drag an override-redirect X11 window. The
  patch adds `layer_move`, and `start_window_move` follows the pointer for both. A layer surface that may be past
  the edge of its output doesn't wait for frame callbacks. A turned output's size is given turned.
  A size a compositor sent before a resize no longer undoes it, and no size falls below one logical pixel: that is
  a protocol error, and it ended breve at launch on any display scaled above 100%.
  `layer_keyboard` changes whether a layer surface may have the keyboard once it is up. A layer surface that takes no
  keys takes them while a grabbing popup of its own is open, and passes them to it; before that Sway sent a menu's
  keys to the app behind. It lets go only after the popup is destroyed, since no focus moves while a grab lasts.
  One that has the keyboard already passes the keys on too, and has them back after. A grab lets clicks through to
  the app's own windows, so a press on one of them closes the popup.
  The same crate also takes `hide_pointer`, which Magnify uses to hide the pointer over its veil: GPUI's
  `CursorStyle` has no hidden style, so with the flag set a pointer entering a window gets no cursor image and the
  window's style is ignored, on Wayland and X11. `layer_move::display_names` tells which output each display is, since
  GPUI's own bounds know only whole scales.
  On X11 the release refreshes a shown window 60 times a second for as long as it is shown. The patch lets the loop
  rest a quarter of a second after the last frame (`REST_AFTER`), until the window wants another.
