# Linux

Shared code reaches the OS through `crate::os`, which is `src/linux/` on Linux (see
[Features](features.md#one-os-layer-two-platforms)). This page covers what Wayland does differently from
Win32, and the decisions that follow from it.

- **Every window is a layer surface.** Wayland lets no app place its own windows, except through
  `wlr-layer-shell`. `os::window_kind` makes each of breve's windows an overlay-layer surface. The island
  is anchored to the top edge only, so the compositor centres it, and `move_window` only resizes. Every
  other window is anchored top-left with its position as the margin, which `move_window` changes through
  `gpui_platform_linux::layer_move` (GPUI has no call for it). It stays on the output it opened on.
  Only windows that take the keyboard ask for it, on demand. Without `WAYLAND_DISPLAY`, a plain popup is
  made instead.
- **breve drags its own floating windows.** A compositor moves toplevels only, and an X11 window manager
  leaves override-redirect windows alone, so our patched `start_window_move` moves them itself. On Wayland it
  follows *relative* motion: surface coordinates shift as the surface moves, and a player pulled out of the
  notch is dragged by a press the notch still holds. `os::grab::handle` starts it, a caption on Windows.
- **A surface past the screen's edge may never draw again.** Compositors hold back its frame callbacks, and
  only a frame of ours moves it back. The patch paces such a window by a timer (`may_be_out_of_sight`).
- **A window learns its scale after it opens.** Every window starts at 1. `os::monitor_at` and `cursor_monitor`
  ask the island's surface for its scale and output, since GPUI's displays know only whole scales.
- **A menu is a popup of the window it was opened from.** A window that takes the keyboard (the notch's menu, a palette that
  doesn't hang from the edge) is an `xdg_popup` with a grab, of the breve window under the
  pointer or else of the island. A layer surface keeps keyboard
  focus to itself until it is clicked, so it could never lose focus and close the way a menu does. A popup
  is placed relative to its parent, which is why the island's width is tracked. A right click on a chip or the stash and Transform's
  choices open breve's own menu (`src/linux/menu.rs`): there is no system one to call.
- **The tray icon's menu is the panel's own.** StatusNotifierItem hosts draw the menu natively from
  DBusMenu, and ksni has no way to ask for the app's own menu instead. The tray icon's menu is built from the
  same `lines` as the notch's, read again each time it opens.
- **A clip is an input region.** The surface is transparent and GPUI draws the notch's rounded shape, so
  `set_clip` only cuts where clicks land, in rectangles. Folded away, the window keeps one pixel, which
  Win32's empty region would hide. Here `Frame::draw` draws nothing at all.
- **Changes wait a turn.** Win32 changes a window by its handle from anywhere. GPUI changes one only
  through the app, which the `os` calls don't carry. `src/linux/window.rs` keeps an `AsyncApp` and the
  handles, and runs each change as its own task, never inside the update that asked for it.
- **Hover is the surface's, not the pointer's.** Wayland never says where the pointer is, only which
  surface it is over. `cursor_over` answers with what the window's last paint saw, and a hover change
  repaints. After the pointer leaves, GPUI still hit-tests its last position, and an element can report a
  hover that isn't there. So the island checks `cursor_over` before it lets a hover keep it open.
- **GPUI carries a drag out.** Win32's drag loop is breve's own (`drag_files_out`). On Wayland the drag must
  start on GPUI's own connection, so `os::draggable` gives a chip or a stash grip a GPUI drag with a file
  payload, which GPUI hands to the compositor once it leaves the window. The compositor reports only that
  the drag ended, so `drag_files_out` answers `Cancelled` and nothing leaves the ledge.
- **No primary display.** GPUI's Wayland backend has none, so the island's output stands in, or the first one
  before the island is up. The pointer's position is known only over one of breve's own surfaces; elsewhere
  `cursor_monitor` answers with the top centre, which is where the notch is.
- **The pointer is asked for by covering the screen.** Quick convert's menu opens at the pointer, from a key or
  another app's menu. `src/linux/pointer.rs` puts unseen surfaces over the whole display until the compositor says
  the pointer entered one, a few milliseconds, off the UI thread. A window with no click of breve's behind it can't
  be a grabbing popup either, so the menu and the Transform panel are layer surfaces (`free_kind`).
- **Quick convert and Send to are offered by the file managers.** None tells another program what is selected in it,
  so `src/linux/file_menus.rs` writes each one's own kind of menu entry into the user's folders, which runs `breve
  --do quick-convert`, or for Send to plain `breve`, with the files. Not an *Open with* entry: a desktop with no
  default app for a type would pick breve to open it.
- **Now Playing follows MPRIS on its own thread.** `src/linux/now_playing/session.rs` matches the
  shared media session of Windows with the MPRIS players on the session bus. MPRIS names no current
  player, so the same rules that pick among Windows sessions pick one playing, then paused. Players
  send `Position` only on a seek, so the timeline is read again on each change and runs on from there.
  Art at an https address (Spotify's) is fetched on a thread of its own and sent with its track again
  when it comes, if that track still shows; the last one fetched is kept, since an album's tracks share it.
- **The clipboard is watched over a connection of breve's own.** Wayland gives the clipboard only to the
  focused window, which the island never is. `ext-data-control`, or `wlr-data-control` before it, gives it to a client without focus, so
  `src/linux/clipboard.rs` binds it on its own connection and thread, apart from GPUI's. That connection also
  owns what breve puts back, since its thread must answer each paste, and so it can't read its own copies:
  they carry `application/x-breve`, are skipped, and are reported to the history directly.
- **The folded island is the top edge.** With no global mouse hook, the folded island keeps its one-pixel
  row as its input region, the width of the peek, so the pointer resting at the top of the screen enters
  it. Its paint reports that as the hook's `Edge` event (`note_edge`), and a file dragged there counts as
  pressed, so the notch opens to take it. A Win32 region hides the same row on Windows.
- **Two glasses, by what the compositor offers.** Its own blur (`ext-background-effect`) is the live one, and the lens
  bends one reading of the screen; a window that can have neither is filled darker ([Glass](glass.md)).
- **Keys come from the desktop.** Wayland gives no app a global hotkey. The clipboard palette's Ctrl+Alt+V is
  asked of the GlobalShortcuts portal, where the desktop picks the keys and may ask the user first. Sway has
  no such portal; there a binding of its own runs `breve --do clipboard`, which the inbox, a Unix socket per
  exe in the runtime folder, hands to the running breve. The same socket makes a second launch show the
  first instead of starting another. The launcher's Alt+Space is asked for the same way, in a portal session of its own,
  the first time breve starts; a kit's shortcut the first time the kit turns on, and turning the kit off only
  stops answering, since the portal can't unbind. The launcher entries' shortcuts are bound together: a session binds
  only once, so a change closes theirs, connection and all, and opens another. The desktop keeps the keys it first gave
  an id, so theirs carry the keys, and changed ones are asked for anew.
- **The HUDs follow the system, not the keys.** Wayland gives no app the keyboard outside its windows, so the
  volume HUD shows each change of the default output that `pactl subscribe` reports, whatever made it, and the
  lock keys show nothing. The sound switcher lists the same server's sinks, and makes one the default with
  `pactl set-default-sink`, which moves what is playing too. Battery, power profile and Bluetooth come from UPower, power-profiles-daemon and
  BlueZ on the system bus. Their proxies don't cache properties: zbus updates a cache from the same
  `PropertiesChanged` breve is handling, so a cached read can still return the old value.
- **X11 where layer-shell is missing.** GNOME's Wayland has no `wlr-layer-shell`, so breve asks the compositor at
  startup and, without it, starts GPUI on X11 (`x11::windowing`), which GNOME serves through XWayland. GPUI makes
  each window override-redirect there, so no window manager places or focuses it, and moves none and cuts no
  input region itself: `src/linux/x11.rs` does both over an X connection of its own, and gives a palette or menu
  the keyboard with `SetInputFocus`, since `_NET_ACTIVE_WINDOW` is ignored for an override-redirect window.
- **Escape borrows the keyboard on Wayland.** X11 can grab the one key; Wayland gives a client every key or none.
  So while a notch the user opened is up, breve holds the keyboard with an unseen surface (`src/linux/hold.rs`,
  shared with the window switcher) and gives it back on any other key, which the app never sees, and when the
  pointer leaves the notch. It is the one exception to the island taking no focus, so a notch opened by hover or a
  drag never does it. The hold is exclusive: Sway takes the keyboard from an on-demand surface at once.
- **Typing windows ask for the keyboard, then insist.** A palette's layer surface takes the keyboard on demand. Most
  compositors focus such a surface as it appears; Sway never does before a click, so one still without focus on its
  second frame is made exclusive (`take_keyboard`). Not from the start: a compositor may keep an exclusive surface
  focused whatever is clicked, and a palette closes by losing the focus. A menu is a grabbing popup, and wlroots
  leaves its keys with whatever had the focus before the grab, so the island takes them for it
  ([breve's GPUI](gpui-fork.md)).
- **`exe::path`, never `current_exe`.** An AppImage runs from a mount with a new name each time, and a package or
  an update replaces the file under a running breve. The start-at-login entry, the inbox's address and a restart
  all need the file the user starts, so they ask `src/exe.rs`.
- **Notifications are overheard, not read.** No notification server keeps a list another client can read, so
  `src/linux/notifications.rs` makes a session-bus connection of its own a monitor (`BecomeMonitor`) of
  `Notify` calls, the server's replies (which carry the id) and `NotificationClosed`, and keeps the list itself.
  A monitor can't send, so dismissing closes the notification over another connection.
- **Every kit's system call has an owner on the bus.** Stay Awake holds logind's inhibitor (its file
  descriptor is the hold) and, for the screen, `org.freedesktop.ScreenSaver`, whose hold ends with its
  connection; Weather asks GeoClue with a ten-second deadline (`smol`'s timer, on zbus's own executor); the Audio
  kit and the volume HUD read the sound server through `pactl`.
- **A window outlives its display.** A compositor closes every layer surface on a display that goes away. GPUI
  would close the window with it, so [breve's GPUI](gpui-fork.md) puts the same surface on another display, or waits
  for one. The island, its lens and the stash keep their state.
- **Fullscreen is the focused window's.** `wlr-foreign-toplevel-management`, or KDE's own list, tells which window is focused and
  fullscreen, on a connection and thread of breve's own (`src/linux/toplevels.rs`, which also keeps the
  [window switcher's](switcher.md) list), and any display counts. Its
  outputs can't narrow that down: Sway leaves them stale when a window moves, and gives every `wl_output` the
  position (0, 0). On X11 it is `_NET_ACTIVE_WINDOW`'s state and place, asked at the gesture.
- **An update restarts by a remembered path.** Linux's `current_exe` follows a renamed file, so once the old
  binary steps aside it names the old one. `update::exe` keeps the path as it was before.
- **A package is updated by its package manager.** Replacing `/usr/bin/breve` alone would leave dpkg, rpm or pacman
  naming a version that isn't there, so `src/linux/update.rs` runs the one that installed breve on the downloaded
  package, as root through `pkexec`. The desktop's polkit agent asks for the password; breve ships no polkit rule to
  skip it, since the packages are unsigned and any program of the user's could then install one as root. For the same
  reason nothing that asks for a password is installed at launch. The Arch package is named `breve-bin`, the name the
  AUR gives a ready-made program: one installed from the AUR takes the release's package as an upgrade, and an AUR
  helper then sees it as up to date.
- **https goes through `curl`.** WinHTTP is the system's own client on Windows; on Linux the system's `curl`
  plays that part, run without following redirects (`src/linux/http.rs`), so it needs no TLS stack of ours ([LocalSend](localsend.md) does).
  Transform's tools are Linux builds pinned beside the Windows ones: FFmpeg's only pinnable static build comes
  gzipped alone with ffprobe as a second download, and ImageMagick's AppImage unpacks itself with
  `--appimage-extract` into `squashfs-root`, whose `AppRun` sets its library paths before running `magick`.
