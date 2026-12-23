# App launcher

The app launcher opens apps and Breve's own commands from the keyboard. It is always there: press **Alt+Space**
and a search drops from the top edge of the screen you are on. Type part of an app's or command's name; the arrows choose a row and
**Enter** opens it.

- **Enter** opens the app, or runs the Breve command.
- **Ctrl+Enter** opens the app as administrator when Windows can elevate it.
- **Ctrl+K** opens the row's actions, such as opening an app's file location or copying its path.

Breve's commands include those of the kits you have on, such as *Magnify*, *Copy Text from Screen*, *Spotless* and *Camera*, and on Linux
*Lock Screen*.

The launcher learns what you open. Of the names your letters begin, the one you open most often and most lately comes
first, so a letter or two is usually enough. Before you type, your favorites are listed first, then what you use most
under **Frequently Used**.

## Files

Type two letters or more and the files and folders whose names fit are listed under the apps. **Tab** turns to a page
of them that shows what is in the chosen one: the picture, the first page of a PDF, the start of a text or code file, or
what a folder holds. Type *Search Files* in the launcher to go there straight away; before you type it lists what you
opened from it before.

- **Enter** opens the file, **Ctrl+O** opens the folder it is in.
- **Ctrl+C** copies the file, to paste in a folder or a chat, and **Ctrl+Shift+C** its path.
- **Ctrl+K** lists these, and *Leave Its Folder out of Search*.

Words can come in any order and be anywhere in the name or in the folders above: `budget downloads` finds the budgets in
Downloads. Small typos and skipped letters are forgiven when little else fits, so `presentaiton` and `brvcfg` still find
`presentation.key` and `breve-config`; numbers are taken as you typed them. To narrow it down, add:

- `.pdf` or `ext:pdf,docx` for an extension, `ray.pdf` for a word and an extension (it finds *x-ray results.pdf* too),
  `*.mp3` for a pattern
- `image:`, `video:`, `audio:`, `doc:` or `archive:` for a kind of file, `folder:` for folders only
- `in:downloads` for files under a folder with that in its name
- `!draft` to leave out names with a word

Only names are searched, not what is in the files. Your home folder and the drives inside the computer are read
to begin with, home first; USB and network drives and single folders are added under **Files** on the
[settings page](settings.md). Caches and the folders programs fill, such as `node_modules`, are left out.

## Aliases and shortcuts

Give the apps and commands you use most a way of their own to be reached. Choose the row, press **Ctrl+K**, and pick
one:

- **Set Alias** (Ctrl+Shift+A) names it for the search: with `gh` as GitHub's alias, typing `gh` always lists it
  first.
- **Set Shortcut** (Ctrl+Shift+K) opens it from anywhere: press the keys, and they are saved. An app that is open
  comes to the front instead of opening again; press again to go round its windows.

Both show on the row, and *Remove Alias* and *Remove Shortcut* take them away. An alias or a shortcut belongs to one
row at a time: set one that another row has and Breve names that row before moving it. *Emojis*, *Magnify* and
*Copy Text from Screen* have a shortcut of their own already, so setting theirs changes that one.

A kit's command keeps its shortcut while the kit is off, but doesn't answer to it.

## Calculator

Type a calculation into the launcher and its answer shows above the results, as Raycast's does. It works out
maths and functions (`square root of 625`, `sum(1, 2, 3)`), units (`10ft in m`, `2rem in px`, `13:24 min/mile in
mph`), money (`15% tip on $80`, `20% off 80 split 3`, `$1000 at 5% for 10 years`), currencies and crypto
(`100 usd in gbp`, `1 BTC in EUR`), dates and time zones (`time in tokyo`, `5pm ldn in sf`, `days until 31 mar`,
`week 44 2026`) and colours (`#ff6363`, `lighten #12F999 by 10%`, `contrast #fff on #12F999`).

- **Enter** copies the answer.
- **Ctrl+Enter** puts the answer in the search, for another calculation on it.
- **Ctrl+Shift+Enter** turns a conversion around: `10ft in m` becomes `3.048 m in ft`.
- **Ctrl+K** lists these, and Copy Question.

Answers you copy or reuse are kept in **Calculator History** (type it in the launcher, or *Show History* under
Ctrl+K): search it, **Enter** copies an answer again, **Ctrl+Enter** puts its question back in the search, and
**Ctrl+Backspace** forgets one.

Exchange rates are fetched only when you type a currency, at most every six hours, and kept for when you are
offline. Times follow your system's 12- or 24-hour clock.

## Snippets

Text you type often is kept here too: **Search Snippets** finds it and **Create Snippet** adds to it. See
[Snippets](snippets.md).

## Emoji

With the **Emoji picker** kit on (it is off to begin with; turn it on in the [Kit Store](kits.md#the-kit-store)),
the launcher has an emoji search too. Press **Alt+Shift+E** for it straight away, or type "emoji" in the
launcher and open **Emojis**; **Esc** goes back to the apps. Type to search by name ("red heart"), by the
`:shortcodes:` chat apps use ("joy") or by everyday words ("lol", "party"); the arrows move through the grid,
and the emoji you pick most come first.

- **Enter** types the emoji where you were, without touching the clipboard.
- **Ctrl+C** (or Ctrl+Enter) copies it instead.
- **Ctrl+Shift+F** pins it to the top of the grid, or unpins it; **Ctrl+Shift+↑/↓** reorders your pins.

Its shortcut is changed beside the launcher's, and the kit's settings choose the skin tone of the emoji that
come in tones and how many columns the grid has. On Linux, Enter copies the emoji, since Wayland lets no app type into another; paste it with
Ctrl+V.

## Changing the shortcut

The launcher's shortcut is beside **Quick convert** under **General** on the [settings page](settings.md). Click **Alt+Space**, then press the keys you want; Escape keeps the old one. A
shortcut Quick convert already has can't be used, and if another app already holds the shortcut the settings page
says so.

A changed shortcut is saved in `HKCU\Software\breve\LauncherShortcut`.

## On Linux

The launcher lists the apps your desktop's menu lists (their `.desktop` files), drawn in your desktop's icon
theme. Apps that run in a terminal, such as Vim or htop, open in `$TERMINAL`, or else the first terminal it
finds (your desktop's own first). **Ctrl+K** also lists an app's own quick actions, such as Firefox's *New
Private Window*. The desktop owns the shortcut:
KDE, GNOME and Hyprland ask once whether Breve may have Alt+Space, and their keyboard settings change it; the
settings page only shows it. On Sway, bind it yourself: `bindsym Alt+space exec breve --do launcher`. There is
no Run as administrator.

An app's or command's own shortcut is asked of the desktop the same way: KDE, GNOME and Hyprland may ask you to agree
to it. Breve brings an open app forward where the desktop tells apps about windows, which GNOME doesn't. Sway gives
apps no shortcuts, so *Set Shortcut* isn't listed there; bind the app in Sway's own config.
