# Arranging windows

Decisions behind [Arrange windows](../user/arrange.md). It follows how Loop behaves; Loop is GPL, so none of its code
or art is here.

- **The hook keeps Caps Lock from Windows until it is known to be a tap.** Windows toggles it on the press, which
  is too early to tell. The hook takes the press; a release within `HOLD` with nothing picked, or a letter typed
  over it, presses it again with `SendInput`, marked so that the hook lets it by. The letter goes in the same call, after
  Caps Lock, so the two stay in order. The lock HUD's hook may run first, so it asks `arrange::keeps`. The right Ctrl is
  never kept: alone it does nothing, and shortcuts need it.
- **Only the keys it uses are taken, and only with a window to arrange.** Over the desktop or a fullscreen app
  the held key is the app's. As in the switcher, a release is taken only if its press was.
- **The veil is for the pointer, not for show.** One transparent window covers the display from the moment the ring opens,
  so moves and clicks reach the ring and no app. It takes no focus, and it is gone once the key is up. A second one
  covers another display only when the window is to go there.
- **One key acts on the window's screen, the pointer on its own.** With the pointer left on another screen, Caps Lock+Left
  would otherwise carry the window off.
- **The visible frame is what is measured.** Windows' resize borders are invisible and part of the window's rectangle; a
  GTK window's shadow is too. Both are worked out from the window at each move, since maximizing and a change of
  scale alter them. X11 window managers restore a window in their own time, so `linux::arrange::place` waits for the
  frame to come back before it reckons the size.
- **Backspace remembers one place per window**, from before the first arranging, and forgets it when the window
  has been moved by hand since (`model::arrange::Past`).
- **On X11 the server toggles Caps Lock itself**, so there breve puts it back after a hold instead. The key is
  grabbed with a frozen keyboard, and `AllowEvents` with `ReplayKeyboard` hands a key that means nothing on to the
  app in front.
- **On X11 the monitors come from RandR.** GPUI knows an X screen only as a whole, however many monitors it spans.
