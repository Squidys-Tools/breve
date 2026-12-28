# Window switcher

Decisions behind the [window switcher](../user/switcher.md).

- **The keys come from a low-level keyboard hook, not `RegisterHotKey`.** Windows reserves Alt+Tab, and the
  switcher needs the release of Alt as much as the press of Tab. The hook (its own thread, installed only while
  the kit is on) takes Tab only while Alt is held, and the arrows, Enter and Escape only while the panel is up.
  It takes a key's release only if it took its press, so no app sees half a keystroke. The rules are
  `model::switcher::Keys`.
- **An unassigned key (VK 0xE8) is pressed when Tab is first taken.** Without it the app in front sees Alt go
  down and up with nothing between, takes that as a tap of Alt and opens its menu bar.
- **The panel never takes the focus**, like the island: the keys reach it through the hook, so the window in
  front keeps its caret until the switch. Switching then needs the foreground lock lifted: an empty
  `SendInput` mouse event makes breve the last process with input, and if `SetForegroundWindow` is still refused,
  `AttachThreadInput` to the front window's thread for the moment of the switch.
- **The thumbnails are DWM's** (`DwmRegisterThumbnail`), live and drawn by the compositor, so breve copies no
  pixels and an open panel costs nothing per frame. Whether DWM draws them above or below GPUI's DirectComposition
  content is not documented, so nothing the panel needs is painted over a thumbnail: the frame's glass is one path
  with the thumbnails cut out (even-odd fill), and the chosen card's fill shows only round its thumbnail and under its
  title. It is a plain fill: GPUI's glass can't bend a thumbnail, only what GPUI drew, and it would be glass on the
  panel's glass. The cut-outs have round corners, which round the thumbnails only if DWM draws them underneath.
- **The panel is the frame's own glass** (`Shape::Panel`): the page capsule's clear glass with the stash's
  corners where there is a lens, and an even fill lighter than the menu's where there is none. The lens is the floating player's kind (a child window under
  GPUI's drawing), but follows the screen only with *Live glass* on: the panel never moves, so a reading taken as
  it opens stays true.
- **It moves as the notch does** (`model::switcher::Motion`): the notch's opening and folding springs, its
  page fade (`model::notch::page_shown`) and settle, from a bar half the panel's width. The grid stays put in the
  middle of the window as the window springs around it, so the DWM thumbnails move only by the window's own
  growth, and fade with the cards through the thumbnail's opacity. The pointer chooses a card only once the panel
  has landed, since a window growing under a still pointer moves the pointer within it. A fold aims past no
  height, so it ends at speed rather than creeping to a hairline. The window goes once folded; the switch itself
  happens at once, before the fold.
- **Minimized windows show a kept picture.** DWM's thumbnail of a minimized window is its folded caption, and
  only the shell sees the last frame DWM keeps. So the hook thread also hears windows coming to the front, leaving
  it and starting to minimize (`SetWinEventHook`), and a reader thread of its own takes a `PrintWindow`
  (`PW_RENDERFULLCONTENT`, so DirectX and browser windows aren't black) of each, shrunk to a card's size; the
  switcher also reads, once, any window it lists that has none. The read runs off the hook thread, since an app
  slow to paint would otherwise stall the keyboard hook past its timeout. The pictures live while the kit is on.
- **The window list follows Windows' own Alt+Tab** (Raymond Chen's rule): visible, titled, not a tool window
  unless it asks for the taskbar, not cloaked (other virtual desktops, suspended UWP frames), and the last active
  popup of its owner. `EnumWindows` already returns them in Z order, which is most recent first. Launchers keep
  a window "hidden" in ways that rule still counts as visible, so a window that isn't minimized must also be
  seeable: not layered at alpha 0, of some size, and on a monitor. That is a property of the window, so no app is
  named.
- **On Linux a surface of its own holds the keyboard, not the panel.** Wayland gives keys only to the focused
  surface, and GPUI can't let go of a layer surface's keyboard while its window is up, so a panel that took it
  would swallow what is typed as it folds away. An unseen one-pixel surface (`src/linux/hold.rs`) takes
  the keyboard exclusively instead, and is dropped before the switch: a compositor focuses no window while a
  surface holds the keyboard. The compositor sends the held modifiers as that surface gets the keyboard, so a tap
  let go before then still switches.
- **On Linux the compositor's binding is a step, not only an opening.** Its bindings run even while a surface holds
  the keyboard, so every Tab after the first arrives as another `breve --do switcher` (`Keys::asked`). The
  GlobalShortcuts portal isn't asked: of the desktops that list windows only Hyprland has it, and there the user
  writes the binding either way.
- **On Linux the order is breve's own memory.** `wlr-foreign-toplevel-management` lists windows in no useful order
  and tells only which is activated, so `model::switcher::Recent` keeps the order from what it says as breve runs;
  windows from before breve started come in the compositor's order until they have been in front.
- **On Linux breve draws the pictures itself**, since no compositor draws one app's window into another's surface. Each
  window has an `ext-image-copy-capture` session (`glass::windows`) while the panel is open, and the compositor
  answers it only once the window has changed, so a still window costs one copy. They are copied, shrunk to the card
  and sent on at most 15 times a second from a thread of their own. The last ones are kept to open with.
- **Two window lists on Linux.** A picture is asked for by a window's `ext-foreign-toplevel-list` handle; what is in
  front, and switching to a window, only `wlr-foreign-toplevel-management` has. They share no id, so
  `model::switcher::pair` matches app and title, and windows alike in both by the order they came.
- **KDE has one list and no live copy.** KWin's `org_kde_plasma_window_management` lists, tells which is in front and
  switches, and its ids are what `org.kde.KWin.ScreenShot2` takes pictures by. That tells of no change in a window, so the
  open panel asks for each in turn. KWin draws and reads each back between its own frames, so breve leaves it at least
  three times as long as a picture took before the next (`glass::windows::kwin`).
- **KWin before Plasma 6.8 answers only a program whose desktop file asks.** `X-KDE-Wayland-Interfaces` and
  `X-KDE-DBUS-Restricted-Interfaces` in `packaging/linux/breve.desktop` do, and KWin finds that file by comparing its
  `Exec` with the running executable's path, so there `Exec` must be a whole path. An AppImage runs from a mount that
  no desktop file names, so it never qualifies.
