# Tray icon and settings

## Tray icon

Breve's icon in the notification area is a b wearing a blue breve (b̆). **Left-click** it to open or close the
ledge. **Right-click** it, or right-click the notch itself, for the menu: *Show ledge* and *Show stash* while
they hold files, *Show floating player* (or *Hide* while it is out), *Clipboard history*, *App launcher*, a line
for each kit that adds one, *Settings…*, *Restart to update* when an update is ready, and *Quit Breve*. The arrow
keys and Enter work in it too, and Escape closes it.

On Windows 11 a new icon starts in the overflow flyout (the ^ arrow); drag it onto the taskbar to keep it
visible.

## Settings page

The settings live in the notch, on the open notch's last page: click the gear in the capsule under the open notch, or
choose *Settings…* in the menu. Its sections run down the left: **Notch** and **General** hold the switches below,
**Store** the [Kit Store](kits.md#the-kit-store), **Clipboard** how long
[clipboard history](clipboard-history.md) is kept, **Files** what the launcher's
[file search](launcher.md#files) reads, and **About** the version, an update waiting (a dot marks the
section) and links to the source and this help. *Quit Breve* is under General.

## Settings

- **Black notch** draws the notch plain black instead of glass. Saved in `HKCU\Software\breve\Look`.
- **Glass** is *Clear* or *Frosted*. Frosted blurs what is behind more and darkens it a little, so text on the
  notch, the stash, the player and the menus stays easy to read over a busy screen. Saved in
  `HKCU\Software\breve\Glass`.
- **Live glass** keeps what the open notch bends up to date as the screen behind it changes. Without it the glass
  shows what was there when the notch opened. It uses a little graphics power while the notch is open. The floating
  player's glass always follows the screen. On Linux the desktop has to blur behind windows for this (Hyprland,
  niri, KDE, COSMIC); its blur then stands in for the bend. Saved in `HKCU\Software\breve\Lens`.
- **Open on hover** opens the notch when the cursor rests on the top edge. Off, the edge brings down only the
  small peek, and a click on it opens the notch. On until you turn it off. Saved in `HKCU\Software\breve\Reveal`.
- **Start with Windows** starts Breve when you sign in. It is off until you turn it on, needs no admin rights,
  and writes `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\breve`. If you move `breve.exe`, the entry
  follows it the next time you start it.
- **Show in Send to** adds Breve to Explorer's *Send to* menu (a `Breve.lnk` in
  `%APPDATA%\Microsoft\Windows\SendTo`). Sending files to Breve parks them on the [ledge](ledge.md) and opens
  the notch, whether Breve is running or not. On Linux the switch is *Send to Breve*, and puts that entry in the
  right-click menu of Dolphin, Nemo and PCManFM, under *Send To* in Thunar, and under *Scripts* in GNOME Files and
  Caja. Off until you turn it on.
- **Receive files** lets phones and computers nearby send files to this one with LocalSend; see
  [LocalSend](localsend.md#receive). Off until you turn it on.
- **Clipboard history** and how long it is kept; see [Clipboard history](clipboard-history.md).
- **Files** has a switch for your home folder and for each drive, *Add folder…* for any other folder, a network share
  included, and *Hidden files*. Home and the drives inside the computer are on until you turn them off; USB, memory card
  and network drives are off until you turn them on. Folders you left out from the launcher are listed there too, to be searched again. Names
  are read once and then kept up to date each time the launcher opens; *Read again* does it now.
- **Quick convert** opens a menu of conversions for the files selected in Explorer when you press its shortcut,
  Alt+F unless you change it beside the switch; see [Quick convert](quick-convert.md). On Linux it is in the file
  manager's right-click menu. Off until you turn it on.
- **Expand snippets** swaps a snippet's keyword for its text as you type it, *At once* or *After space*; see
  [Snippets](snippets.md). On until you turn it off.
- **Volume HUD** lets Breve take the volume keys; see [HUDs](huds.md).
- **Sound switcher** is the shortcut that moves the sound to another output, Alt+Shift+S unless you change it; see
  [HUDs](huds.md#switching-the-sound-output). Listed while *Volume HUD* is on.
- **Caps Lock HUD** shows Caps Lock and Num Lock going on or off; see [HUDs](huds.md).
- **Glance** shows downloads, Bluetooth audio and running timers in the notch; see [Glance](glance.md).
- **Check for updates** keeps a nightly build up to date; see below. On until you turn it off. Saved in
  `HKCU\Software\breve\Updates`.
- **App icon** is *Dark*, *Light* or *Auto*, which matches the taskbar and changes with it. It sets the icon in
  the notification area, in Start and in Installed apps; Explorer shows `breve.exe` itself dark either way. A
  build from source or from CI is always blue, so you can tell it from a nightly. Saved in
  `HKCU\Software\breve\Icon`.

## Updates

A nightly build looks for a newer nightly when it starts and every 4 hours, and downloads it quietly into
`%LOCALAPPDATA%\breve\update`. When one is ready the notch shows *Update ready* for a few seconds; click it for
the settings page's About, then *Restart to update*. The tray icon's menu has *Restart to update* too, and
*Check for updates* to look right away; the notch says what it found. Breve swaps
its own `breve.exe` and starts again; *Start with Windows* keeps working. An update you don't restart into is
installed the next time Breve starts. Breve only installs an update signed with its publisher's key.

On Linux every format does the same, with the download beside Breve's data in `~/.local/share/breve`. A Breve
installed from a `.deb`, an `.rpm` or the Arch package asks for your password on *Restart to update*, as any install
does, then has your package manager put the new package over the old one. So does an AppImage or a plain program in a
folder that isn't yours to write to. An update that needs a password never installs by itself: it waits until you
choose *Restart to update*. If it can't be installed, the notch says so and the nightly's page opens. On an
image-based system such as Fedora Silverblue, *Download update* opens that page instead.

Only nightlies update. A build from source or from CI never does.

## Start and uninstalling

`breve-setup.exe` installs Breve in `%LOCALAPPDATA%\Programs\breve` and starts it; a Breve already running from
there quits first, and the new one starts in its place. A nightly puts itself in Start (a `Breve.lnk` in
`%APPDATA%\Microsoft\Windows\Start Menu\Programs`) and in *Settings > Apps > Installed apps* the first time it
runs, so Start's search and launchers such as Raycast find it. Starting it again while it runs opens the ledge. If you move `breve.exe`, both follow it the next time you
start it.

Installed with Scoop, Breve lives in Scoop's folder and updates itself the same way. `scoop update breve` skips it while it
runs. Remove it with `scoop uninstall breve`, not from Installed apps, which would leave Scoop thinking it is still there.

*Uninstall* in Installed apps quits Breve, removes it from Start, startup and *Send to*, and deletes `breve.exe`.
Your ledge, clipboard history and settings stay in `%LOCALAPPDATA%\breve` and `HKCU\Software\breve`; delete
them by hand if you want them gone. Breve was first called topsy: a topsy install, its settings and its state
move over on the first launch of a Breve one.

## From a script

What the tray icon's menu does, and more such as clearing the ledge, can be done from a script or the
launcher: `breve.exe --do open ledge`, `--do fold`, `--do set black on`. Breve does it as if you had clicked, and never takes the focus. The full list is in [Running](../operations/running.md#driving-a-running-breve).

## Quitting

*Quit Breve* in the menu or *Quit* on the settings page quits and removes the icon.
