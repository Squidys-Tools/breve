# GPUI traps

The mistakes that keep biting in breve's GPUI code. Each one compiles; most abort or hang only at runtime.

- **Inside a closure, use the closure's own `cx`.** `entity.update(cx, |this, cx| ...)`, `cx.listener(...)` and
  `cx.spawn(async move |this, cx| ...)` hand the closure its own context. Reaching for the outer `cx` from inside
  is a second borrow of the app.
- **Updating an entity that is already being updated panics.** A handler on the island that calls back into the
  island through its `Entity` (directly, or through something that does) is a double update. Work on `this`, or
  defer with `cx.spawn` / `cx.defer`.
- **Dropping a `Task` cancels it.** `cx.spawn` and `cx.background_spawn` return a `Task`; awaiting it, calling
  `.detach()`, or storing it in a field keeps it alive. A task stored in a field stops when its owner is dropped,
  which is often what you want (a timer that should die with its view).
- **Never pump messages inside a GPUI handler.** `DoDragDrop`, `ShellExecute`, `TrackPopupMenu`, modal dialogs and
  anything else that runs a message loop deliver the window's messages to GPUI while the app is borrowed, and
  the process aborts. It crashed the app about one run in five in the e2e before it was fixed. Run them from a
  `cx.spawn` task or a thread of their own; a thread also keeps a slow call (a UAC prompt, a cold network path)
  from freezing the island.
- **Never resize or move the window inside `render`.** The move is synchronous, `WM_SIZE` reaches GPUI mid-draw,
  and GPUI never learns the new size. Do it from a foreground task. See [Glass](glass.md).
- **Call `cx.notify()` only when what is drawn changed.** Every notify is a render; breve should render nothing
  at idle (`scripts/count-renders.ps1`).
- **Nothing draws unless it is asked to.** GPUI 0.3.0 redrew every window at every refresh on Windows, which hid a
  missing request; [breve's](gpui-fork.md) doesn't. A new source of frames goes through `cx.notify()`,
  `window.refresh()`, `on_next_frame` or `request_animation_frame`. When updating GPUI, check the idle wakes with
  `scripts/measure-use.ps1`.
- **A window is shown once its first frame is drawn**, on Windows, and draws nothing while it is hidden or cloaked.
  Code that sets its style must keep `WS_VISIBLE` as it finds it: with the bit set early, Windows takes the window for
  shown and GPUI's own showing does nothing. GPUI shows it before any task its first draw spawned has run, so one that
  is placed by `Frame::sync` opens with `show: false` and is activated after that (`frame::open_window`).
- **A window opens on a later turn.** `open_window` returns a `Task`, and the window, its `HWND` and its
  entity exist only once it resolves; `frame::when_open` runs what needs them then. Code that checks whether
  one is open (a `Global` holding its handle) can see none while one is still opening.
- **Don't trust `WindowOptions::focus` to keep a window inactive** on Windows; see [Findings](findings.md).
- **`group_active` alone never fires.** An element gets no hitbox for it, so it never hears the press. Give the
  element a `group` of its own, or anything else that needs a hitbox (`hover`, a listener).
- **An `img` is never shorter than its picture's own shape makes it**, even with a size on both axes: a picture taller
  than its box spills out below, and `ObjectFit::Cover` crops to that larger element. Give the `img` the box's
  `aspect_ratio` too, as the Camera kit does.
