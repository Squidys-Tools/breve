# Snippets

A snippet is text you type often, kept under a short keyword: an address, a signature, a reply. Type the keyword in
any app and Breve swaps it for the text.

To make one, open the [launcher](launcher.md) and choose **Create Snippet**. Give it a name, the text, and a keyword if
you want it to expand as you type. A keyword that starts with a symbol, such as `;sig` or `!addr`, never fires in the
middle of ordinary writing. *Create Snippet* starts from whatever you already typed in the search.

A keyword expands the moment it is typed. If yours are ordinary words, set **Expand** under **General** on the
[settings page](settings.md) to *After space*: they then wait for a space or punctuation, which stays.
**Expand snippets** turns expanding off and leaves your snippets in the launcher.

## Finding one

Open **Search Snippets** in the launcher and search by name, keyword or text.

- **Enter** puts the snippet in the app you came from.
- **Ctrl+Enter** copies it.
- **Ctrl+E** edits it, **Ctrl+N** makes a new one and **Ctrl+D** duplicates it.
- **Ctrl+Backspace**, twice, deletes it.

## Placeholders

Placeholders are filled in as the snippet goes out. The pills under the form's text add them for you.

| Placeholder | Becomes |
|---|---|
| `{cursor}` | Nothing: the cursor lands there |
| `{clipboard}` | The text you copied last; `{clipboard offset=1}` is the copy before it, from [clipboard history](clipboard-history.md) |
| `{date}`, `{time}`, `{datetime}`, `{day}` | Now. `{date offset="+3d"}` is in three days, `{date format="yyyy-MM-dd"}` has your own format |
| `{argument name="Name"}` | An answer Breve asks you for first. `default="…"` fills it in, `options="a, b"` offers a choice |
| `{snippet name="Signature"}` | Another snippet's text |
| `{uuid}` | A new random id |

Add `| uppercase`, `lowercase`, `trim`, `percent-encode` or `json-stringify` to change what goes in:
`{clipboard | trim}`.

## Coming from Raycast

In Raycast, run *Export Snippets*. In Breve's launcher, run **Import Snippets** and pick that file. Snippets you
already have are left out, and one whose keyword is taken comes in without it. **Export Snippets** writes the same
kind of file, which Raycast reads too.

Your snippets are in `%LOCALAPPDATA%\breve\snippets.json` (`~/.local/share/breve/snippets.json` on Linux). They stay
on your computer.

## On Linux

Keywords expand on Sway, Hyprland, niri, river and labwc, in apps that tell the
desktop what is typed in them, such as GTK ones. Terminals and Chromium (so Chrome and most chat apps) don't: there,
put a snippet in from the launcher. On GNOME, KDE and X11, and beside Fcitx or IBus,
nothing expands and Enter in the launcher copies the snippet, ready for Ctrl+V.
