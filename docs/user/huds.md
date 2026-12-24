# HUDs

When the volume, the brightness or the battery changes, or Caps Lock or Num Lock is pressed, the notch drops down
a little wider and shows it: an icon and a bar lit up to the level, for the battery what happened, the charge and a
battery cell, and for Caps Lock or Num Lock whether it is now on. It folds away 1.5 seconds after the last change,
later if the cursor is on it. Over the open notch it shows as a pill across the top instead.

With [Glance](glance.md) off, a zip or an extraction that fails says so here, for 6 s.

The battery shows when it is plugged in, when it falls below 20% and 10% (or is unplugged below 20%), and when it
is full on the charger. It also shows when Energy Saver turns on or off, by hand or on its own at the battery
threshold you set in Windows' *Power & battery* settings; when it comes on with a low battery, the one HUD says
both. On Windows older than 11 24H2, Battery Saver stands in for Energy Saver.

## Volume

With the *Volume HUD* setting on (the default), Breve takes the volume keys from Windows, so Windows' own volume
flyout no longer shows, and steps the volume itself, as Windows does. Turn *Volume HUD* off in the settings
window to give the keys back to Windows (see [Tray icon and settings](settings.md)).

On Linux the desktop keeps its volume keys. Breve shows each change of the output's volume instead, from the
keys, a slider or another app, and *Volume HUD* off stops showing it. The battery's saver there is the
*Power Saver* power profile.

## Switching the sound output

The volume's drop ends in the icon of what is playing the sound: speakers, headphones, earbuds or a screen. Click
the drop and your other outputs open under it, a headset with its battery where the PC knows it. Click one and the
sound moves there; the drop then shows that output's own volume. The list stays for three seconds after a click, and
for as long as the cursor is on it, so you can check it or pick another.

- On Home, the same list opens under the player, from the icon beside the one that floats it.
- **Alt+Shift+S** goes to the output that played last. Hold Alt and Shift and keep tapping S for the next one, and
  let go to pick. Change the keys beside **Sound switcher** under **General** on the
  [settings page](settings.md); they answer while *Volume HUD* is on.
- *Switch Sound Output* in the [launcher](launcher.md) does what one press of the keys does.

With a single output there is nothing to switch to, so the drop only shows the volume. On Linux nothing tells Breve
that you let go of the keys, so it picks when you stop tapping.

## Caps Lock and Num Lock

Pressing Caps Lock or Num Lock shows whether it is now on or off. The keys still work as they always do; Breve
only watches them. Turn *Caps Lock HUD* off in the settings to stop it.

## Good to know

- Brightness shows only for displays that report it to Windows (a laptop's own panel, usually not an external
  monitor), and Windows' own brightness flyout still shows beside it.
- Volume keys that a keyboard's own software handles without sending the standard keys don't reach Breve.
- The volume and lock HUDs show over a fullscreen video or game.
- A PC without a battery shows no battery HUD.
- Switching moves every app's sound, calls included, unless you gave an app an output of its own in Windows.
- Headphones that are paired but not connected aren't listed. Connect them first, and they are.
