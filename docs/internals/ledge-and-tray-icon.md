# Ledge, tray icon and settings

Decisions behind [the ledge](../user/ledge.md) and [the tray icon and settings](../user/settings.md).

## Ledge

- **Startup never looks at the saved files.** A dead network share would stall launch. Chips come back as `…`
  and are settled off the UI thread, which drops entries whose files are gone. Files moved or deleted while
  parked are checked off the UI thread each time the notch opens.
- **Four chips to a page, and a file that lands never moves the row.** Past four, the row turns a whole page at a
  time (`src/island/open_view/ledge_strip.rs`, rules in `model::ledge` and `model::pages`, which the Kits page
  shares), with a dot for each page in the header's empty middle, over the notch's black rather than its glass.
  Pages are fixed, chips 1 to 4, 5 to 8 and so on, so the last may be part full: one that always ended on the
  last chip would shift each time a file landed on it. The page's dot swells instead, unless the page shows. The
  notch's size doesn't change with the count. A file parked while the ledge is off screen leaves the row on its
  page, so opening shows it with nothing sliding. The row keeps its page when the notch folds.
- **Files spring in and out; the row stays still.** Each chip has springs of its own, for its place and its size
  (`model::ledge::Row`): one that lands grows where it belongs, several at once a moment apart, and one that leaves
  shrinks where it was. Only the chips after one that left move, gliding up without a bounce. A chip that has left is
  drawn until it is out, so its picture is freed then and not when the ledge lets it go, but nothing can be done with
  it. The chips' hit areas are in their places at once and only their looks glide: with them gliding, a second
  click where a chip's cross was would open the next file instead of taking it off. Off screen what leaves is gone at
  once, and what lands springs in when the ledge next shows, as the notch opens for a drop.
- **No rename on the ledge.** The island never takes focus, so it can't hold a text field. The stash's rename
  takes focus for the field and hands it back (see [Findings](findings.md)).
- **A chip's picture is the shell's, except for PDFs.** Windows draws a PDF's thumbnail only through a handler
  the PDF app registers; with a browser as the default there is none and the shell returns a generic icon. So
  `icon::pixels` draws the first page with pdfium when it is installed. Parking a file never downloads pdfium;
  only Transform does.
- **Zips are written and extracted on a worker thread**, and what they made is deleted if they fail half-way or
  are cancelled.
  Links and junctions inside a folder are left out. An entry name is checked by `model::archive::entry_path`
  before anything is written, including the names Windows would trim into `..`.
- **Ctrl and Shift are read with `GetAsyncKeyState` at the click**, not from GPUI's event: the island never has
  the keyboard, so its thread's key state, which GPUI reads, can be stale.
- Opening a chip and its menu pump messages, so they run off the handler; see [GPUI traps](gpui.md).

## Tray icon

- The icon lives on its own thread with a hidden window, re-adds itself when Explorer restarts
  (`TaskbarCreated`), and is removed on Quit.
- **The menu is a glass window of breve's own**, not a Win32 menu, so it can have the notch's glass. Unlike the
  island it takes the focus while it is up, as a menu does: the click on the icon lets the tray thread make its
  hidden window foreground, the menu takes it from there, and it closes when it loses it, checked a frame
  later in case it was only lent for a moment. A choice that opens a window of breve's (*Clipboard history*)
  leaves the foreground with the hidden window, so that window may come to the front; any other (*Settings…*
  too, which only opens the notch) hands it back.
- **One list of settings.** The open notch's settings page and `--do set` are both built from the list in
  `src/settings/mod.rs`, and each reads its value from where it is saved, so a switch from a script shows on the
  page. A new toggle is a variant there, an arm in each of its matches, and what the island does about it
  (`Island::on_setting`).
- **Start with Windows and Send to are never created by themselves.** Each is off until turned on. At launch the
  Run value and the Send to shortcut are repaired if the exe they point at is gone, and only by a nightly: a
  development or scratch build (often run from `%TEMP%`) adopting them would make Windows start a throwaway exe.
- **A second launch hands over to the running breve.** Explorer's Send to starts `breve.exe` with the chosen
  paths; Start starts it with none; *Uninstall* passes `--uninstall`; a script passes `--do <command>`. Each new
  process sends its launch (`WM_COPYDATA` to a message-only window, `breve.inbox`) and exits: the running one
  parks the paths, opens the notch, quits, or does the command. All but Send to only go to a breve running the
  same exe, so a development
  build and the installed nightly run side by side.
- **Only a nightly registers itself** in Start and Installed apps (`src/install.rs`), rewriting both at every
  launch so they follow the exe. A build without a release stamp never does, so no worktree's build lands in
  Start. Uninstall removes only entries that start its own exe.
- **The settings are a page of the open notch, not a window.** Nothing on it is typed into, so it needs no focus, and
  it springs open and folds like the rest of the island. It reads the saved values when it is turned to (not
  every frame, since some are registry reads) and after the menu changes one.
