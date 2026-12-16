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
  content is not documented, so the panel paints nothing over a thumbnail: the frame's glass and each card are
  one path each with the thumbnails cut out (even-odd fill), and the ring sits outside the card. The cut-outs have
  round corners, which round the thumbnails only if DWM draws them underneath. A minimized window has no picture
  worth showing, so its card holds its app's icon instead of a thumbnail.
- **The panel is the frame's own glass** (`Shape::Panel`): even, lighter than the menu's, with the stash's
  corners and the lens where the live glass is up. The lens is the floating player's kind (a child window under
  GPUI's drawing), but follows the screen only with *Live glass* on: the panel never moves, so a reading taken as
  it opens stays true.
- **The window list follows Windows' own Alt+Tab** (Raymond Chen's rule): visible, titled, not a tool window
  unless it asks for the taskbar, not cloaked (other virtual desktops, suspended UWP frames), and the last active
  popup of its owner. `EnumWindows` already returns them in Z order, which is most recent first.
- **On Linux it is a stub.** Listing other apps' windows needs a compositor protocol
  (`wlr-foreign-toplevel-management`) and hearing Alt+Tab a compositor binding or the GlobalShortcuts portal;
  the Linux port has neither for the switcher yet.
