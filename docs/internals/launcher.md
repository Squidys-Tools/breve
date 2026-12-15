# App launcher

Decisions behind the [app launcher](../user/launcher.md).

- **It is a focused window of its own, not the island**, for the same reason as the clipboard palette: it is
  typed into, and the island never takes focus. It remembers the window in front when the hotkey fired and hands
  the focus back when it closes.
- **The index is the shell's AppsFolder, cached on disk.** The cache is read once when the launcher starts, then
  the AppsFolder is re-enumerated on a worker thread when the launcher is opened or the kit starts, never on a
  timer. Commands are breve's own `--do` names under `breve:` ids, so a row does exactly what the inbox command
  would.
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
