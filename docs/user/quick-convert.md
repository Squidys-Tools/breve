# Quick convert

Quick convert turns the files you have selected into another format without opening anything first. Select
files in Explorer or on the desktop, press **Alt+F**, and a ring of what they can become opens at the pointer.
On Linux, right-click them and choose *Quick convert*; see [On Linux](#on-linux).

## Turning it on

Quick convert is off until you turn it on: the *Quick convert* switch under **General** on the
[settings page](settings.md). Off, Breve holds no shortcut.

## The ring

- **Convert** opens a second ring with the formats files of that kind convert to, the same list as
  [Transform](transform.md)'s Convert, less the one they all already are. It shows when all the files are of
  one kind.
- **Zip** puts the files in one zip beside them.
- **Extract** unpacks each zip into a folder beside it. It shows when every file is a zip.
- **More** opens the Transform panel with the files, for anything that needs options.

The middle of the ring shows the file, or a stack for several, with how many there are and their size. Point at
a choice and it says what you would get, such as *PNG to WebP*. The highlight takes its colours from the file's picture. Click a
choice, or point at it and press Enter. You can also press, slide to another choice and let go there. The arrow keys and Tab move around the ring. On the second ring, Escape,
Backspace or a click off the choices goes back; on the first, they close it. A file's choices are always in the same places, so a flick toward one soon becomes habit. Unlike
the notch, the ring takes the keyboard while it is open, and hands it back to the window you were in when it
closes.

The work runs as a Transform job: its cards show in the bottom-right corner, the results are saved beside the
originals and parked on the [ledge](ledge.md). With no Explorer window in front, the shortcut uses the chips you
have selected on the ledge.

## On Linux

While Quick convert is on, it is in the right-click menu of Dolphin, Nemo and PCManFM, under *Send To* in Thunar,
and under *Scripts* in GNOME Files and Caja. Breve has to be running. A file manager you install later gets it the
next time Breve starts. Turning Quick convert off takes it out again.

A file manager doesn't tell Breve what you have selected, so there the shortcut takes the files you last copied:
select them, press Ctrl+C, then the shortcut. Chips you have selected on the ledge come first. The shortcut comes
from your desktop, which may ask you about it once and is where you change it. On one that gives none, such as
Sway, bind a key to `breve --do quick-convert`. GNOME doesn't let Breve see copied files, so use the menu there.

## Changing the shortcut

Click the shortcut beside the switch, then press the keys you want, such as Ctrl+Alt+K. It needs Ctrl, Alt or
Win, and a letter, a digit or F1 to F24. Escape keeps the old one. Pressing Alt+F again brings the default back.

Alt+F is also the key for the *File* menu in many apps, so while Quick convert is on, those apps no longer get it.
If another app already holds the shortcut, the settings page says so; record another one.

The setting is saved in `HKCU\Software\breve\QuickConvert`, and a changed shortcut in
`HKCU\Software\breve\QuickConvertShortcut`.
