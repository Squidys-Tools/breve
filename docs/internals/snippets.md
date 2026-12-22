# Snippets

Decisions behind [snippets](../user/snippets.md). The rules (keywords, placeholders, the file) are in
`model::snippets`, the library in `src/snippets.rs`, and each platform hears and types in its `typing.rs`.

- **It is not a kit.** Snippets are pages of the launcher, which has no switch either; only expanding while you type
  has one, and with it off, or with no keyword saved, nothing listens at all.
- **Windows hears keys through Raw Input, not a low-level hook.** A hook sits in the path of every keystroke on the
  machine, and Windows drops one that answers late. Raw Input tells afterwards, so breve can't delay typing. The
  price is that breve can't swallow the keyword's last letter, so it takes the whole keyword out with Backspaces.
- **What was typed is never kept.** Only the last few characters are held, in memory, and they are dropped on a click, a
  caret key, a shortcut or a change of window. The log says that a keyword matched, never what was typed.
- **Short text is typed, long text or text with line breaks is pasted.** A line break typed as Enter sends the message in
  a chat app; pasted, it doesn't. The paste borrows the clipboard: what it held is copied aside byte format by byte
  format and put back, and the snippet is marked so that no clipboard history, breve's and Windows' included, keeps it.
- **Linux is an input method** (`input-method-v2`). Wayland shows no app another's keys, but an input method is told the
  text before the caret and may replace it, which is what expanding needs, with no keyboard access and no
  clipboard. A desktop has room for one, so breve steps aside when the environment names Fcitx, IBus or another, and
  binds only while there is a keyword. `{cursor}` needs a key press, sent through a virtual keyboard that has only Left.
- **The file is Raycast's.** `snippets.json` is the list Raycast exports (`name`, `text`, `keyword`), so import, export
  and the library are one format. Placeholders are Raycast's too, and one breve doesn't know stays as text rather than
  vanishing from a snippet. A file that can't be read is renamed, never written over.
- **A snippet that asks something goes through the launcher.** The keyword's window is remembered and gets the focus back
  before the text goes in, as with an emoji.
