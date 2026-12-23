# Clipboard history

Breve keeps what you copy: text, links, colours, code, images and files, each with the app it came from. Press
**Ctrl+Alt+V** and the **palette** drops out of the top of the monitor under the cursor, like the notch: a search
field over a list of your copies, pinned ones first and the rest by day, with a preview of the selected one beside
it.

## Using it

- **Type** to search, the text in copied images included. **Up/Down** pick an entry.
- **Enter** (or a double-click) pastes into the window that was in front; the footer names it.
  **Ctrl+Enter** or **Ctrl+C** only copies.
- **Ctrl+P** pins an entry, **Delete** removes it, **Tab** shows only the pinned ones.
- **To paste several in a row**, mark them with **Shift+Enter** (or Ctrl+click), then press **Enter**: they are
  pasted in the order you marked them, texts a line each. **Esc** unmarks them.
- **Ctrl+K**, the footer's *Actions* or a right-click opens the same actions in a panel; type to narrow it.
- **Esc** or the ✕ clears the search, then folds the palette away.

The preview shows the whole start of a text, code coloured, a link's site, a colour's swatch, the image or the
files, with its size below it. Its row in the list shows when it was copied and, unless it has a picture of its
own, the app's icon.

## Settings

History is kept 7 days by default. Choose 1, 7 or 30 days or forever under Clipboard on the settings page,
whose *Clear* empties it but for the pins; pinned entries never expire. Turn history off there or from the tray
icon's menu (see [Tray icon and settings](settings.md)).

History is kept in `%LOCALAPPDATA%\breve\clipboard`.

## Good to know

- Blank copies, text over 1 MB and copies marked private (as password managers mark them) are never kept.
  The same thing copied again within 2 seconds counts once.
- Unlike the notch, the palette takes the keyboard while it is open. It hands focus back to the window that was
  in front when you close it or paste.
- A paste waits for that window to come back to the front before pasting. If it never does, no keys are
  sent and the entry stays on the clipboard. PuTTY gets Shift+Insert, everything else Ctrl+V; a
  terminal that pastes only on Ctrl+Shift+V ignores it, so paste there yourself.
- If another app holds Ctrl+Alt+V, the palette can't open, and the hotkey can't be changed.
- On Linux the desktop owns the keys: KDE, GNOME and Hyprland ask once whether Breve may have Ctrl+Alt+V,
  and their keyboard settings can change it. On Sway, bind it yourself:
  `bindsym Ctrl+Alt+v exec breve --do clipboard`.
- The text in an image is read on your computer, the first time you open the palette after copying it, and
  kept beside it. On Linux it needs [Tesseract](https://github.com/tesseract-ocr/tesseract), as
  [Copy text](kits.md) does.
- On Linux Breve can't press keys in other apps, so **Enter** only copies. Marked texts, or marked files, are
  copied together; images and mixtures can't be.
- Rich text and HTML are kept as plain text. The palette lists the newest 100 matches.
- Links show their site's icon, and a selected link shows its page's preview: its picture, title and
  description. Both are fetched once, over https, from public sites only; that is the only network traffic
  history makes. A link with what looks like a key or credential in it is never opened, as some links act
  when opened. *Clear unpinned* removes the previews but leaves the saved icons, which name the sites you
  copied from.
