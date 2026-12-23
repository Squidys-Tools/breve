# Findings: focus and input

What Windows and GPUI actually do about activation and injected input, found by testing. The island must never
take the foreground (AGENTS.md, rule 2 of what we never compromise on), and these are the ways it would.

- **`WindowOptions::focus` covers only the moment a window is first shown.** GPUI shows a `focus: false` window with
  `SW_SHOWNA`, but a click or an activation after that still activates it. So breve applies
  `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` + topmost as soon as the window exists, and `SetForegroundWindow` back to
  whatever had focus. After that nothing activates the island, including expanding the open notch mid-drag (checked in
  the e2e). `show: false` is no substitute: GPUI then shows and paints the window only at `activate_window`, which
  takes the foreground. The stash's window is made at launch, so nothing is created in the middle of a drag.
- **`WS_EX_NOACTIVATE` only keeps a click from taking the foreground from another app.** While breve holds the
  foreground itself (its clipboard palette is in front), a click on the island still made it the active window,
  as GPUI leaves `WM_MOUSEACTIVATE` to `DefWindowProc`. The island's window is subclassed to answer
  `MA_NOACTIVATE`.
- **A popup menu needs its owner in front.** `TrackPopupMenu` doesn't close on a click elsewhere unless its owner
  is the foreground window. The chips' and the stash's menus are owned by a hidden window on a thread of its
  own, which is made foreground for the menu and hands foreground back to the window that had it after, or keys
  go nowhere until the next click.
- **Menus open on the button's release.** Opened on the press, the release still goes to the window under it and
  the menu never gets the keyboard: Esc and its access keys do nothing. The chips, the stash and the clipboard
  palette all do this.
- **A keyboard hook that takes a key takes its release only if it took the press.** Swallowing a release whose
  press went elsewhere (Escape closing a menu) leaves the key held down for the whole system, and the next drag
  anywhere cancels itself. The Escape hook follows `model::escape`.
- **The share sheet only comes up over the foreground window.** Otherwise it reports success and never asks for
  the files, so *Share…* brings the stash (or the island) to the front first.
- **`SetCursorPos` does not reliably reach `WH_MOUSE_LL`**; test input must be `mouse_event`/`SendInput`.
- **Windows that are typed into take focus.** The clipboard palette and the stash's rename field are ordinary
  focusable windows; each remembers the window that was in front and hands focus back when it
  goes. The Transform panel takes focus too but doesn't hand it back. The island and the result cards never take
  focus.
