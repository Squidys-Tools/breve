# Lock screen

On Linux, `breve --lock` locks the session and shows the clock over the cover of what is playing, with a card to
skip, pause and see how far along it is: Droppy's lock screen, for Wayland. Type your password and press Enter
to unlock.

## Using it

- **Start it** from *Lock screen* in the tray icon's menu, with `breve --lock`, or with `breve --do lock`.
  To lock on a timer or a key, point whatever you use at `breve --lock`: a Sway binding
  (`bindsym $mod+l exec breve --lock`), `swayidle -w timeout 300 'breve --lock' before-sleep 'breve --lock'`, or
  hypridle's `lock_cmd`.
- **Let the system ask for it.** Switch on *Lock screen* in the settings and a running Breve starts the lock screen
  whenever logind asks to lock the session (`loginctl lock-session`, a laptop lid or an idle daemon that uses
  it). It's off by default, so it never races a locker you already use.
- **Type** to unlock: any key brings up the password field (so does a click). Backspace edits, Escape puts the
  field away, and it puts itself away after 20 seconds. After three wrong passwords each one costs a longer wait.
- **The player** shows whatever your media players report, with the buttons of its card working on the lock
  screen. Nothing playing leaves the clock on a quiet gradient.
- **It runs only while locked.** Nothing of it is running when the screen is unlocked.

## The background

By default the clock sits over the blurred cover of what is playing. Choose something of your own with
`breve --lock-background`:

| Command | What it does |
| --- | --- |
| `breve --lock-background gradient <photo>` | A smooth gradient in the colours of the photo, picked for you. |
| `breve --lock-background photo <photo>` | The photo, filling each screen and cropped to fit. |
| `breve --lock-background video <file>` | A short video, looped. |
| `breve --lock-background cover` | Back to the player's cover. |

Photos can be JPEG, PNG, WebP, GIF, BMP or TIFF. A video is played by FFmpeg, which Breve downloads the first time
you choose a video (or uses the one on your path) and runs only while locked. A moving background costs: around
half a core for two 1080p screens, so a photo or a gradient is kinder on a laptop's battery. If the file is gone
when the screen locks, the cover is shown instead. The player's card stays over whatever you choose.

## Where it works

It needs a compositor that lets other programs lock the session (`ext-session-lock-v1`): Sway, Hyprland, niri,
river, labwc and COSMIC do; GNOME and KDE draw their own lock screen and don't. The password is checked by PAM
with the `breve-lock` service if your system has one, else `login`; `BREVE_LOCK_PAM` names another.

## If it goes wrong

If breve is killed while the screen is locked, the screen stays locked. That is the protocol, not a bug: nothing
may be able to unlock a session by crashing a locker. Run `breve --lock` again (from a text console with
`WAYLAND_DISPLAY` set if you can't reach the screen) and unlock it with your password.
