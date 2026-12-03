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
- **Audio**: a volume bar for every app playing sound, after Droppy's Audio Control. Drag along an app's bar to
  set its volume, or click the speaker beside it to mute it; moving a muted app's bar unmutes it. It is the
  same volume as in Windows' volume mixer, so a change in either shows in both.
- **Stay Awake**: keeps the computer and its screen from going to sleep, after Droppy's. Scroll the wheel beside
  the mug, or click a length on it, to pick how long: ∞ until you stop it, or ten minutes at a time up to five
  hours. Then click the mug to start. The ring around it counts the time down. Pause lets the computer sleep
  again but keeps the time left for when you resume; Stop ends it.
- **Lyrics**: the words of the song playing, line by line as it is sung: the line being sung in white, the
  next ones fading below it, the one just sung above. The words glide up as each new line starts.
- **Notifications**: what is in Windows' notification center, newest first. Click one to open its app, hover
  and click × to dismiss it, or *Clear* to dismiss them all. While it is on, a new notification also shows in
  the notch for a moment; click it there to open its app.
- **AI stats**: a receipt of your time with Claude Code and Codex, after Droppy's: time spent, tokens used, what
  Claude's tokens would have cost at API prices, and how many days in a row you've used them. Click it to see
  the last 7 days, the last 30, then Codex's plan limits when Codex reports them.

## Choosing them

Click **Edit** at the top of the Widgets page. The widgets dim and stop taking clicks: drag one onto another to
move it there, click the **−** in its corner to take it out, and click a dashed tile at the end to add that
widget. **Done**, or turning the page, ends editing. With every widget off the page says so and offers **Add
widgets**. Calendar, Pomodoro and System stats are on to begin with. Saved in `HKCU\Software\topsy\Widgets`.

## The Droplet Store

Every widget is a droplet, and the Droplet Store lists them all: under **Store** on the settings page, from
**Store** beside **Done** while editing the Widgets page, or *Droplet Store…* in the tray icon's menu. Filter by
shelf, or **Added** for the ones that are on. Each says in a line what it does and anything it reaches beyond
topsy for, such as your location. Click one to put it on at the end of the Widgets page, or to take it out.
Every droplet is built into topsy, so nothing is downloaded. A droplet with settings of its own has a gear in
its row: Calendar's first day of the week, Weather's units, the Pomodoro's chime and *Keep going* (each phase
starts the next by itself), and whether Stay Awake keeps the screen on too.

Some droplets reach beyond the Widgets page while they are on:

- The Pomodoro and Stay Awake add a line to the tray icon's menu to start or stop them, count down in the notch
  while they run, and say so when you rest on the top edge while they are paused.
- Lyrics shows the line being sung when you rest on the top edge, and a small **L** badge after the song's
  title in the Home player once it has found the words. Click the badge to open the lyrics beside the player;
  click it again to close them.
- **Checksum** has no widget: it adds *Copy SHA-256* to the right-click menu of files on the shelf and in the
  basket. For several files it copies a line each, with the name after, as `sha256sum` writes them.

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
- **Lyrics** come from [LRCLIB](https://lrclib.net), a free, open lyrics database: topsy sends it the song's
  title and artist, and nothing else, the first time you look at the widget during a song. Most songs have words
  timed to the music; for one with words but no times, the card spreads them over the song, so it is only
  roughly in step. A video's title is tidied up (*Official Video*, *VEVO*) before it's looked up.
- **Notifications** reads the notification center the way Windows' own widgets can. Windows may ask once whether
  topsy may read your notifications; if you refuse, the widget says so, and clicking it opens Settings › Privacy &
  security › Notifications. Nothing shows in the notch while Do not disturb is on, while an app is full screen,
  or for an app whose banners you turned off. Windows still shows its own banner too.
- **AI stats** reads the transcripts Claude Code (`~/.claude/projects`) and Codex (`~/.codex/sessions`) keep on
  your PC, from the last 30 days; nothing is sent anywhere. Time counts the stretches you were working with an
  agent, leaving out pauses over five minutes. The API value is an estimate at Anthropic's list prices, for
  Claude's tokens only: Codex's are counted but not priced. It reads again when you turn to the widgets, at most
  every 30 seconds, and only what was added since.
- The Pomodoro's chime and message come from a timer set for the end of the session, so nothing ticks while the
  tray is folded. Quitting topsy stops the timer.
