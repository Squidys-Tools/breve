# Quick convert

Quick convert turns the files you have selected into another format without opening anything first. Select
files in Explorer or on the desktop, press **Alt+F**, and a ring of what they can become opens at the pointer.

## Turning it on

Quick convert is off until you turn it on: the *Quick convert* switch under **General** on the
[settings page](settings.md), or *Options > Quick convert* in the tray icon's menu. Off, topsy holds no shortcut.

## The ring

- **Convert** opens a second ring with every format files of that kind convert to, the same list as
  [Transform](transform.md)'s Convert. It shows when all the files are of one kind.
- **Zip** puts the files in one zip beside them.
- **Extract** unpacks each zip into a folder beside it. It shows when every file is a zip.
- **More** opens the Transform panel with the files, for anything that needs options.

The middle of the ring shows the file, or a stack for several, with their size; while you point at a choice it says
what that choice will do. Click a choice, or point at it and press Enter. The arrow keys and Tab move around the
ring. On the second ring, the middle, Escape or Backspace goes back; on the first, they close it, as a click
outside it does. A file's choices are always in the same places, so a flick toward one soon becomes habit. Unlike
the notch, the ring takes the keyboard while it is open, and hands it back to the window you were in when it
closes.

The work runs as a Transform job: its cards show in the bottom-right corner, the results are saved beside the
originals and parked on the [shelf](shelf.md). With no Explorer window in front, the shortcut uses the chips you
have selected on the shelf.

## Changing the shortcut

Click the shortcut beside the switch, then press the keys you want, such as Ctrl+Alt+K. It needs Ctrl, Alt or
Win, and a letter, a digit or F1 to F24. Escape keeps the old one. Pressing Alt+F again brings the default back.

Alt+F is also the key for the *File* menu in many apps, so while Quick convert is on, those apps no longer get it.
If another app already holds the shortcut, the settings page says so; record another one.

The setting is saved in `HKCU\Software\topsy\QuickConvert`, and a changed shortcut in
`HKCU\Software\topsy\QuickConvertShortcut`.
