# Live-desktop checks (`scripts/`)

These drive the real desktop, so they move your cursor and/or show a window for a few seconds. Run one at a time,
from one worktree at a time, and keep your hands off the mouse while one runs: a real click lands among the
injected ones and fails it (the `e2e-ledge` "flake" was exactly that). The checks that click inside the open notch or
measure it run with `BREVE_NO_MEDIA`, since whatever is playing changes the peek they click. Judge focus and
footprint on a release build (see [Building](building.md)). Each script states its usage in its header. They share their helpers
(waiting on the log, injected input, starting breve and stopping it by its own PID) in `scripts/lib/Breve.psm1`.

- `e2e-drag.ps1`: starts a genuine OLE file drag from a fixture window, jiggles it with injected input,
  verifies the stash opens under the pointer without taking focus, releases the drag on it, and checks the drop
  arrives with the right file name. It checks that the window under the drop point is breve's first and aborts
  otherwise, so a drag is never released unless the stash is there to catch it. Then it checks the stash is
  still open seconds later, drags its stack onto a separate app (`drop-target.ps1`), and checks the file landed
  there and the emptied stash closed.
- `e2e-textdrag.ps1`: a jiggled drag of text, not files. The stash opens (the hook can't tell), the drop target
  refuses the drag, the empty stash closes at once while the button is still down, a second jiggle doesn't
  reopen it, and nothing lands.
- `e2e-stash.ps1`: seeds a saved stash with a file that no longer exists, checks it comes back without it,
  brings it up with *Show stash* from the notch's menu without taking focus, opens the list from the pill,
  renames a tile with real keystrokes (the field gets the keyboard, the file is renamed on disk, the focus goes
  back, the new name is saved), opens the share sheet for it and checks it asked for the file, then restarts
  the app and checks the renamed file came back.
- `e2e-ledge.ps1`: seeds a ledge, clicks the peeking notch open and turns to the ledge, drags a chip onto a
  separate app (a fixture window, `drop-target.ps1`) and checks it received the file and the chip left, cancels a drag with Escape (the
  chip stays), removes a chip with its cross without opening it, drives a chip's right-click menu with keys
  (Escape picks nothing, R removes the chip, the foreground comes back), opens a folder chip in Explorer, clears the
  ledge, and finally drops a file from another app onto the island to prove it is still a drop target after
  being dragged out of. Escape is held for 250 ms, as the drag loop polls the key.
- `e2e-tray.ps1`: checks the real notification area: the icon is registered with the shell and drawn there, left
  click toggles the ledge, the menu's items work (real keystrokes) and *Show ledge* leaves it once the ledge is
  empty, *Start with Windows* writes and then clears the real Run value, *Show in Send to* creates the shortcut
  (pointing at the exe) and removes it, right-clicking the notch opens the menu, and Quit exits cleanly and removes
  the icon. It handles an auto-hidden taskbar, and briefly sets the shell's "show this icon" flag for breve under
  `HKCU\Control Panel\NotifyIconSettings`; that flag, the Run value and the `Look` value are restored when it
  finishes, and so is any Send to shortcut it found.
- `e2e-commands.ps1`: drives the island only with `breve --do`, never the cursor: opens it, turns its pages,
  folds it, clears a seeded ledge, switches *Black notch* on and back (the `Look` value is restored), checks an
  unknown command and a missing breve are told apart by exit code, and quits. The foreground window never changes.
- `e2e-switcher.ps1`: opens probe windows of its own (three plain, one at opacity 0, one off every screen), holds
  Alt+Tab, minimizes one probe, and holds it again. It screenshots each panel and reports how many cards it holds
  and how much of each probe's colour shows, so it runs headless too (a GitHub Windows runner). The minimized
  probe's blue still shows through its kept picture, and neither hidden probe is offered. Needs the Window
  switcher kit on, as a new lineup has it.
- `e2e-launcher.ps1`: presses Alt+Space over a window of its own sixteen times, letting go of Alt sooner or later, and
  follows the launcher's window about every millisecond: it only ever shows at the top centre, grows without a
  stall, has the focus, and goes on Escape. Uses a data folder of its own. Its timings on a GitHub runner, which draws
  in software, are slower than a PC's.
- `e2e-shortcuts.ps1`: gives a small app of its own, in the Start menu for the run, a shortcut and an alias in the
  launcher with real keystrokes, then checks the shortcut opens it, brings it forward from behind another window
  without opening a second, and does the same for the Settings app; that keys another program holds are refused; and
  that a removed shortcut does nothing. Uses a data folder of its own, so your own aliases and shortcuts stay as they
  are. Runs headless too (a GitHub Windows runner).
- `e2e-files.ps1`: makes a small folder of files, has breve read only that, and searches it from the launcher with real
  keystrokes: files are found, with a typo too, one made or deleted meanwhile is or isn't, Ctrl+C puts one on the clipboard,
  Enter opens one, and a folder left out is gone. It captures the previews and the Files settings. Uses a launcher folder of
  its own. Runs headless too (a GitHub Windows runner).
- `e2e-snippets.ps1`: types keywords into a text box of its own and reads what lands: a short snippet, one behind a
  letter (left alone), Shift still down, keys typed straight after, lines with `{cursor}`, a long one, one that asks a
  question, and one chosen in the launcher; the clipboard keeps what it held. It runs on a GitHub Windows runner too,
  in builds started by hand. `-Apps` goes on to a rich text box, the import and export dialogs, Edge (40 rounds with
  something else on the clipboard each time), a console, Windows Terminal and Notepad, in about four minutes.
- `e2e-arrange.ps1`: puts a probe window in a half, a third, a corner, the whole screen and back with Caps Lock and
  keys, checks that a tap of Caps Lock still toggles it and that arranging never does, then holds it, moves the
  pointer round the ring with a screenshot at each place, and lets go. It turns the Arrange windows kit on for the
  run and restores the saved lineup. Runs headless too (a GitHub Windows runner).
- `check-overlay.ps1`: the notch starts hidden (nothing hit-testable), comes down when the cursor rests on the
  top edge, then only the notch is hit-testable, and it folds once the cursor leaves; neither launching nor the
  reveal changes the foreground window. Last, it puts a borderless fullscreen window in front (`fullscreen.ps1`)
  and checks the edge no longer reveals. Run it on a release build.
- `check-explorer.ps1`: opens Explorer windows on scratch folders, selects files in them through Shell
  automation, and checks what `breve --check-selection` reads back: one file, a zip, several, none, the showing one
  of two tabs both ways, a second window in front, and a file on the desktop. Quick convert reads the selection
  through Explorer's own objects, which Windows updates have changed before, so run it after a feature update.
- `check-displays.ps1`: switches the primary monitor to a narrower resolution for a few seconds (not saved, and
  put back however the script ends) and checks the top edge above the new centre brings the notch down, then the
  same once the mode is back. The screen goes black for a moment at each switch.
- `check-glass.ps1`: the blur proof described in [Glass](../internals/glass.md). Shows a stripe window
  (`stripes.ps1`) at the top of the screen for about 50 s.
- `trace-width.ps1` / `shot.ps1`: sample or screenshot the notch (or, with `shot.ps1 -Rect`, any part of the
  screen, such as the stash) to look at the animation as composited (`trace-width.ps1` needs
  `BREVE_GLASS=solid`). Captures go in `/shots`, which is gitignored.
- `measure-idle.ps1` / `count-renders.ps1` / `measure-use.ps1`: idle footprint, re-render count, and what starting,
  the notch, the launcher and typing cost, with the threads that wake at idle; see
  [Measurements](measurements.md).
