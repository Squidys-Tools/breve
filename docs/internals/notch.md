# Notch

The island hangs from the top edge like a MacBook's notch: square at the top, rounded at the bottom, with a
small concave flare (an "ear") either side where it meets the edge. The OS window *is* the notch: it is resized
and re-centred every frame as the spring moves (see [Glass](glass.md)). User-facing behaviour is in
[The notch](../user/notch.md).

- **Reaching for it needs the hook.** Nothing on screen could notice the cursor on the top row above a hidden
  notch, so the mouse hook watches for it (`crates/model/src/edge.rs`). It reports only arriving and leaving, so there is
  still no polling. The 150 ms dwell keeps a sweep across the top from flashing it.
- **Folding asks the OS where the cursor is.** The fold timers read the cursor position rather than
  waiting for a hover "leave", which a cursor flicked off the edge doesn't always deliver. So one stays booked for as
  long as the notch is out, under the cursor too: cancelling it when the cursor arrives leaves only the "leave" to
  fold the notch.
- **Escape needs a keyboard hook.** The island has no focus to hear Escape, so a low-level keyboard hook
  (`src/win32/escape.rs`) is installed only while a notch opened by a click or the tray icon is open. It takes
  Escape from the app in front unless a mouse button is down (Escape then cancels a drag), a menu is up, or a
  window of breve's is in front (the Transform panel and the clipboard palette take Escape themselves).
- **Fullscreen is checked, not tracked.** Whether the foreground window fills the monitor under the cursor is
  asked when the edge, a drag to it or a jiggle happens, so it costs nothing in between. Games drag the mouse
  about freely, hence the rule. A maximized window doesn't count (with an auto-hidden taskbar it overhangs the
  monitor too), nor does the desktop.
- **It hangs from the primary monitor, and follows it.** When the displays change, the notch and the edge that
  reveals it move to the primary monitor's top centre, at its scale. GPUI's windows keep the display broadcasts to
  themselves, so a hidden window of breve's own hears them; a scale change reaches only the windows on that
  monitor, so it is heard as the island's own resize.
- **Hidden is a 1 px window with an empty region.** GPUI can't draw into an empty window, and keeping the window
  avoids recreating it and the activation that brings (see [Findings](findings.md)).
- **It is raised whenever it appears.** At launch the island hands the foreground back to the app that had it,
  which puts that app above it if it is topmost too, and other topmost windows can come along while it is hidden.
  The move that shows the notch also puts it at the top of the topmost band, without activating it.
- **Black at the edge, glass below, measured from Droppy.** Sampled from Droppy's own screenshots: solid black
  for the top 45% of the notch (of the height it is opening to, so the glass rises out of the black instead of the
  black sliding down as it grows), then a straight fade to about 44% black at the bottom edge, so the backdrop's own
  colour shows through darkened, never greyed; ears that reach out about 14% of the height (16 px open);
  and a light rim along the bottom edge, fading out up the sides where the notch is black. The closed notch is
  black all the way down. The ears are GPUI paths with their handles halfway in (softer than a circle, as
  Droppy's are) and are part of the window region.
- **It opens with a bounce and leaves by sliding up.** Opening springs a little looser than the rest of breve
  (`SpringConfig::OPEN`, about 10% over, as macOS notch apps do). The page fades in over the second half of the
  growth and is held to the notch's top, not centred, so it doesn't ride the overshoot. GPUI can't blur an
  element, so where those apps blur the page into focus, breve fades it and lets it drop a few pixels into
  place. A late frame (the first draw of a page) pauses the motion rather than jumping it: no frame moves a
  spring more than 1/30 s. Closing, the notch keeps its size, its page and its glass and slides straight up
  through the top edge (`model::slide`, `src/island/leaving.rs`), in 200 ms, or 140 ms for a small drop (the
  peek, a HUD, a glance's row). It is critically damped and aimed at twice the way, so it starts soft and
  crosses the edge at speed instead of creeping up to it. The capsule tucks in under it as it goes.
- **Sliding, the window still never leaves the screen.** Moved up past the edge it would show on a monitor
  above. It stays at the top edge instead and shrinks to what is left below, with everything in it (the body, the
  ears, the rim, the glass) drawn as far up as the notch has slid (`frame::Hang`).
- **Out of sight before it is at rest.** The island's mode changes at once, as for any close, but what is on
  screen (`Island::on_screen`) stays the open notch or the peek until it has gone. The HUD and the glances keep
  what they showed for it to leave with. A HUD or a glance that comes along meanwhile drops down after an open
  notch has left, and catches a small drop on its way. Opened again on the page it is leaving with, the notch
  comes back down as it was; its bounce stretches it, as moving it lower would leave a gap under the edge.
- **Onto a glance it folds instead.** When the open notch closes onto a row that stays (a download), it shrinks to
  it where it hangs, critically damped (`FOLD`), the page gone in the first quarter: slid away, it would show
  the row through its glass. The peek's line shows only in the peek, so a notch opening passes through the
  peek's size empty rather than flashing "3 on ledge" on its way.
