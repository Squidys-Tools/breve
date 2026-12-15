# Lock screen

On Linux, `breve --lock` locks the session and shows the clock over the cover of what is playing, with a card to
skip, pause and see how far along it is: Droppy's lock screen, for Wayland. Type your password and press Enter
to unlock.

## Using it

- **Start it** with `breve --lock`. Breve doesn't lock by itself, so point whatever locks your screen at it: a
  Sway binding (`bindsym $mod+l exec breve --lock`), `swayidle -w timeout 300 'breve --lock' before-sleep
  'breve --lock'`, or hypridle's `lock_cmd`.
- **Type** to unlock: any key brings up the password field (so does a click). Backspace edits, Escape puts the
  field away, and it puts itself away after 20 seconds. After three wrong passwords each one costs a longer wait.
- **The player** shows whatever your media players report, with the buttons of its card working on the lock
  screen. Nothing playing leaves the clock on a quiet gradient.
- **It runs only while locked.** Nothing of it is running when the screen is unlocked.

## Where it works

It needs a compositor that lets other programs lock the session (`ext-session-lock-v1`): Sway, Hyprland, niri,
river, labwc and COSMIC do; GNOME and KDE draw their own lock screen and don't. The password is checked by PAM
with the `breve-lock` service if your system has one, else `login`; `BREVE_LOCK_PAM` names another.

## If it goes wrong

If breve is killed while the screen is locked, the screen stays locked. That is the protocol, not a bug: nothing
may be able to unlock a session by crashing a locker. Run `breve --lock` again (from a text console with
`WAYLAND_DISPLAY` set if you can't reach the screen) and unlock it with your password.
