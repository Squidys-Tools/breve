# App launcher

Decisions behind the [app launcher](../user/launcher.md).

- **It is a focused window of its own, not the island**, for the same reason as the clipboard palette: it is
  typed into, and the island never takes focus. It remembers the window in front when the hotkey fired and hands
  the focus back when it closes.
- **The index is the shell's AppsFolder, cached on disk.** The cache is read once when the launcher starts, then
  the AppsFolder is re-enumerated on a worker thread when the launcher is opened or the kit starts, never on a
  timer. Commands are breve's own `--do` names under `breve:` ids, so a row does exactly what the inbox command
  would.
