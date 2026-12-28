# App launcher

Decisions behind the [app launcher](../user/launcher.md).

- **It is a focused window of its own, not the island**, for the same reason as the clipboard palette: it is
  typed into, and the island never takes focus. It remembers the window in front when the hotkey fired and hands
  the focus back when it closes.
- **It is part of breve, not a kit.** It starts with the island and has no switch, so every surface that
  reaches it (the tray menu, `--do launcher`, the shortcut) can count on it. A lineup saved while it was a kit
  still names `launcher`; the kits drop an id they don't know.
- **Rows are entries of a `Kind`, and the kind decides the rest.** An app, a breve command or a page of the
  launcher's own: `model::launcher` gives each kind its section, its Enter action and its actions panel, and
  the view matches on it, never on an id. A new kind of row is a variant and a compile error everywhere it
  needs an answer.
- **Matching decides what is listed, use decides the order**, as in zoxide, whose frecency the launcher keeps.
  A weighted sum of the two lets use barely show: after one letter every name starting with it would sit above
  an app opened all day whose second word does. So the match is only a coarse band (alias, exact name, start of a word, inside a
  word, scattered letters), and use orders each band.
- **Files are entries too, but not of the index.** A search asks `file_search` for the likeliest few at each
  keystroke, on the UI thread, since that takes less time than handing it over would. They have no favorites, alias or
  shortcut: a file is found again by its name, and what was opened before comes first (`files.json`). How they are found
  is in [File search](file-search.md).
- **A preview is read on one thread, and only the last one asked for.** Going down a long list replaces the wish
  rather than queueing it, so the disk is read for the rows still on screen. The whole file is never read: 64 KB of
  text, or the picture the platform's own thumbnailer makes. A file kept only in the cloud is not fetched for it.
- **Every command breve has is listed, a kit's while the kit is on**, from one table in `commands.rs` that runs
  the same `--do` words the inbox does, so the launcher is the one place everything is reached from.
- **Opening is `os::launch`, one interface per platform**, beside `os::apps` which lists. What a platform
  can't do is a constant there (`CAN_ELEVATE`), which the rules take as a fact, so the view never asks
  `cfg!` and Linux shows no Run as Administrator.
- **On Linux an app's quick actions are its desktop actions**, kept in the index by name and run by their
  place in the entry, read again from the `.desktop` file when chosen. Its icon is looked up through the
  theme the desktop names (KDE's `kdeglobals`, GTK's `settings.ini`, then GNOME's setting) and the themes it
  inherits, by each `index.theme`'s folders, then the old fixed hicolor folders and `pixmaps` for themes
  without one.
- **The index is the shell's AppsFolder, cached on disk.** The cache is read once when the launcher starts, then
  the AppsFolder is re-enumerated on a worker thread when the launcher is opened or breve starts, never on a
  timer. Commands are breve's own `--do` names under `breve:` ids, so a row does exactly what the inbox command
  would.
- **An alias or a shortcut belongs to an entry's id**, in `bindings.json` beside the favorites, and to one entry at a
  time (`model::launcher::bindings`). An exact alias outranks every name and the calculator, which may work the same
  letters out as a unit.
- **Only the shortcuts of listed entries are registered**, so an uninstalled app or a kit that is off holds no keys.
  Whatever changes the list calls `shortcuts::arm`, which registers them all again, on one thread; on Windows the old
  thread is joined first, since its keys are free only once it has ended.
- **A shortcut to an open app brings its window forward.** `os::running` says which app each window is, and
  `model::launcher::running` picks one. On Windows a window is an app's by the app id it or its package states, else
  by its program, unless several entries start that program (the consoles `mmc.exe` opens): then the app is opened as
  before rather than a wrong window shown.
- **Pages replace the list in the same window** (`Page` in `palette.rs`): Esc on a page turns back to the
  list, and the page's own keys, drawing and motion are matched on there.
- **Footers, keys and round buttons are one set** (`src/controls.rs`), shared with the clipboard and the notch. Enter's
  action is the only filled button; the others are words until pointed at. A key goes by its name, and `Enter`,
  `Backspace` and the arrows are drawn as icons: as characters they came from whichever font Windows fell back to.
- **The emoji picker is a page of the launcher, not a window of its own.** It needs the same focused, typed-into
  notch, so its shortcut opens the launcher on that page and "Emojis" in the list turns to it. Opened by its
  shortcut, the launcher reads no app index until the list is asked for.
- **An emoji is typed, not pasted.** On Windows it goes to the app in front as Unicode keystrokes
  (`KEYEVENTF_UNICODE`), so the clipboard keeps what it held. Wayland gives no app that, so on Linux it is copied.
- **On Linux the emoji are pictures** drawn with swash from Noto Color Emoji. GPUI's text falls back through
  cosmic-text's list, where DejaVu Sans comes first and draws many smileys in outline, and GPUI won't take a
  font without Latin letters as a text's own family.
- **Emoji keywords are CLDR's English annotations**, generated into `crates/model/src/emoji/keywords.txt` by
  `scripts/gen-emoji-keywords.sh` (Unicode-3.0 licence, like the `emojis` crate's data). They are looked up by
  glyph without U+FE0F, so rerun the script after bumping `emojis` or new emoji go without keywords.
- **The calculator's rules are pure** (`model::calc`): fend-core does the arithmetic and units, jiff the dates
  from its own bundled zone data, and "now" is passed in, so every phrasing is unit tested at a fixed moment. fend
  runs under a step budget: an expression like `10^10^10^10` gives up in a fraction of a second rather than
  hanging the launcher, which works it out on the UI thread at every keystroke.
- **Exchange rates are fetched on demand, never polled**: only when a query names a currency (a lone `$` in
  `15% tip on $80` doesn't) and the saved rates are over six hours old. They come from the free currency API's
  daily `usd.json` (fiat and crypto in one file, no key) through jsDelivr or its mirror, saved beside the index.
