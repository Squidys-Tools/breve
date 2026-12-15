# App launcher

The app launcher opens apps and Breve's own commands from the keyboard. Press **Alt+Space** and a search drops
from the top edge of the screen you are on. Type part of an app's or command's name; the arrows choose a row and
**Enter** opens it.

- **Enter** opens the app, or runs the Breve command.
- **Ctrl+Enter** opens the app as administrator when Windows can elevate it.
- **Ctrl+K** opens the row's actions, such as opening an app's file location or copying its path.

Apps you use most can be favorites; they are listed first before you type. Opening an app or command also teaches
the launcher to put it higher the next time.

## Changing the shortcut

The launcher is a kit and is on to begin with. Its shortcut is beside **Quick convert** under **General** on the
[settings page](settings.md). Click **Alt+Space**, then press the keys you want; Escape keeps the old one. A
shortcut Quick convert already has can't be used, and if another app already holds the shortcut the settings page
says so.

Turn the launcher off in the [Kit Store](kits.md#the-kit-store); off, Breve holds no shortcut for it. A changed
shortcut is saved in `HKCU\Software\breve\LauncherShortcut`.

## On Linux

The launcher lists the apps your desktop's menu lists (their `.desktop` files). The desktop owns the shortcut:
KDE, GNOME and Hyprland ask once whether Breve may have Alt+Space, and their keyboard settings change it; the
settings page only shows it. On Sway, bind it yourself: `bindsym Alt+space exec breve --do launcher`. There is
no Run as administrator.
