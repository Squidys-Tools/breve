# Shelf widgets

The tray's third page, after Droppy's, is a grid of small widgets: click the grid icon in the capsule under the
open tray, or swipe sideways past the [shelf](shelf.md) (see [The notch](notch.md)). The widgets come in one
after another as the page turns.

- **Calendar**: today, its week number and the month. The arrows look at other months; click the date to come
  back to this one.
- **Pomodoro**: a focus or break timer. Pick *Focus* or *Break*, set the minutes with − and + while it is
  stopped, then play. When the time is up you hear a chime and the notch says so for a moment, even with the
  tray folded away; the timer is then ready for the other one.
- **System stats**: how busy the processor is and how much memory is in use, each with a graph of the last
  minute or so.
- **Weather**: the temperature and conditions where you are, today's high and low, and the next few hours.
- **Audio**: a volume slider for every app playing sound, after Droppy's Audio Control. Drag an app's slider to
  set its volume, or click the speaker beside it to mute it; moving a muted app's slider unmutes it. It is the
  same volume as in Windows' volume mixer, so a change in either shows in both.
- **Stay Awake**: keeps the computer and its screen from going to sleep, after Droppy's. Scroll the wheel beside
  the mug, or click a length on it, to pick how long: ∞ until you stop it, or ten minutes at a time up to five
  hours. Then click the mug to start. The ring around it counts the time down. Pause lets the computer sleep
  again but keeps the time left for when you resume; Stop ends it.

## Choosing them

Click **Edit** at the top of the Widgets page. The widgets dim and stop taking clicks: drag one onto another to
move it there, click the **−** in its corner to take it out, and click a dashed tile at the end to add that
widget. **Done**, or turning the page, ends editing. With every widget off the page says so and offers **Add
widgets**. The same choices are under Widgets on the settings page (see [Tray icon and settings](settings.md)).
Calendar, Pomodoro and System stats are on to begin with. Saved in `HKCU\Software\topsy\Widgets`.

## Good to know

- Widgets only do anything while you are looking at them: the stats are sampled once a second and the weather is
  fetched while the Widgets page is up, never in the background. The graphs start where you last left them.
- **Audio** lists the apps with sound open on your default output device, one row per app however many windows
  or tabs it plays from; Windows' own system sounds are left out. It is off until you turn it on.
- **Weather** asks Windows where you are, so it is off until you turn it on. Windows needs *Location services*
  and *Let desktop apps access your location* on (Settings › Privacy & security › Location); if they are off the
  widget says so and clicking it opens that page. It shows the weather for your position, without a town name.
  Forecasts come from [Open-Meteo](https://open-meteo.com) (data CC BY 4.0), at most every 30 minutes,
  sending your position rounded to about a kilometre. Fahrenheit or Celsius follows your region's measurement
  system.
- **Stay Awake** is off until you turn it on in the settings. It asks Windows to stay awake the way a video
  player does, and lets go when its time is up, when you switch the widget off, or when topsy quits. Closing a
  laptop's lid or choosing *Sleep* still puts it to sleep.
- The Pomodoro's chime and message come from a timer set for the end of the session, so nothing ticks while the
  tray is folded. Quitting topsy stops the timer.
