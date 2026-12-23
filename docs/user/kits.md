# Kits

The open notch's third page, after Droppy's, is a grid of small kits: click the grid icon in the capsule under the
open notch, or swipe sideways past the [ledge](ledge.md) (see [The notch](notch.md)). The kits come in one
after another as the page turns. They sit side by side, then in columns of two, and the page grows to show four.
Past four, the kits go on to further pages of four, with a dot under them for each page. Scroll the wheel, swipe
sideways or click a dot to turn to another page of kits; a swipe past the first or last turns the notch's page.

- **Calendar**: today, its week number and the month. The arrows look at other months; click the date to come
  back to this one.
- **Focus mode**: a focus or break timer. Pick *Focus* or *Break*, set the minutes with − and + while it is
  stopped, then play. When the time is up you hear a chime and the notch says so for a moment, even with the
  notch folded away; the timer is then ready for the other one.
- **System stats**: how much memory and disk space is in use (the disk your home folder is on), each turning
  amber at 80% and red at 90%, then how busy the processor is and how fast the network is downloading and
  uploading, each with a graph of the last 40 seconds. The network speed counts your
  network cards only, so a VPN or a virtual machine's adapter doesn't count the same traffic twice.
- **Weather**: the temperature and conditions where you are, today's high and low, and the next few hours.
- **Audio**: a volume bar for every app playing sound, after Droppy's Audio Control. Drag along an app's bar to
  set its volume, or click the speaker beside it to mute it; moving a muted app's bar unmutes it. It is the
  same volume as in Windows' volume mixer (on Linux, the sound server's, as in `pavucontrol`), so a change in
  either shows in both.
- **Stay Awake**: keeps the computer and its screen from going to sleep, after Droppy's. Scroll the wheel beside
  the mug, or click a length on it, to pick how long: ∞ until you stop it, or ten minutes at a time up to five
  hours. Then click the mug to start. The ring around it counts the time down. Pause lets the computer sleep
  again but keeps the time left for when you resume; Stop ends it.
- **Lyrics**: the words of the song playing, line by line as it is sung: the line being sung in white, the
  next ones fading below it, the one just sung above. The words glide up as each new line starts.
- **Notifications**: what is in Windows' notification center, newest first; on Linux, what arrived since Breve
  started. Click one to open its app, hover
  and click × to dismiss it, or *Clear* to dismiss them all. While it is on, a new notification also shows in
  the notch for a moment; click it there to open its app.
- **AI stats**: what your Claude Code and Codex use would have cost at API prices, after T3 Code's usage
  page: the total, each agent's share, and a column per day for the last 30 days (Claude in coral, Codex in
  blue). Click it to see the tokens instead: cached, fresh input and output, with what the cache saved, and how
  long you worked. The chip in its corner picks today, the last 7 days or the last 30.
- **Cleaner**: finds what your PC keeps only to be quick again, in four groups: temporary files, app caches,
  browser caches and developer caches (npm, pip, NuGet, Go, uv, Cargo, Gradle). Click **Scan** to see each group's size,
  untick the ones to keep, then **Clean**. Everything goes to the Recycle Bin (the Trash on Linux), so a cleaning
  can be undone, and the card says how much it freed and how many files it could not move. On Linux it leaves the
  folders of JetBrains IDEs and Android Studio alone, since they hold your Local History.
- **Spotless**: locks the keyboard so you can wipe it. Pick one to ten minutes with − and +, then **Lock the
  keyboard**: the screens go black (or dim, in the kit's settings) with a countdown, and no key reaches any app.
  Press Esc five times in quick succession to unlock early. It also unlocks by itself with a chime when the time
  is up. The tray icon's menu has *Wipe the keyboard* for it too.
- **Magnify**: a magnifying glass for the screen, after Droppy's. It has no card: press Alt+Shift+M (changed
  beside the other shortcuts on the settings page) or choose *Magnify the screen* in the tray icon's menu. The
  display holding the pointer freezes, and a round lens follows the pointer over it. Scroll to zoom from 1.5× to
  8×, Ctrl+scroll to change its size, click or press Esc to put it away. The pointer hides while the lens is up.
  The lens zooms evenly across its middle, and at its edge squeezes the screen in, so text streaks round it, then
  carries on a little under a soft haze and fades into the screen, with no line round it. Breve remembers the zoom
  and size.
- **Copy text**: copies text you can't select, from a video, a picture, an error box or a locked PDF, after Droppy's
  Text Capture. Press Alt+Shift+T (changed beside the other shortcuts on the settings page), or choose *Copy text from
  the screen* in the tray icon's menu or *Copy Text from Screen* in the launcher. Every display holds still: drag
  over the text and let go, and it is on the clipboard, with its first line shown in the notch. Esc or a right
  click gives up. Code keeps its indentation, and a table's columns are parted by tabs, so it pastes into a
  spreadsheet's cells. Turn off *Keep line breaks* in the kit's settings to copy each paragraph as one line. On
  Windows, pictures on the ledge and in the stash have *Copy text* in their right-click menu too.
- **Emoji picker**: every emoji in a searchable grid, after Droppy's. It has no card: press Alt+Shift+E, or type
  "emoji" in the [app launcher](launcher.md#emoji) and open *Emojis*. Its settings choose the skin tone and the grid's columns.
- **Camera**: a mirror in the notch, to check how you look before a call, after Droppy's. Click its card, or choose
  *Camera* in the tray icon's menu (`breve --do camera`), and the camera fills the open notch, mirrored. The ✕,
  the Kits button, turning the page or folding the notch puts it away, and the camera turns off with it. Nothing
  is recorded or saved. On Windows it needs *Let desktop apps access your camera* in Privacy & security; on
  Linux it reads the first `/dev/video*` camera, which you may need to be in the `video` group for.
- **Remove background**: lifts the subject out of a picture, after Droppy's. Right-click pictures on the ledge or
  in the stash and choose *Remove background*, or click its card or *Remove background…* in the tray icon's menu
  (`breve --do cutout`) to pick them. The open notch shows the result as it finishes: pick what goes behind the
  subject (transparent, white, black, or the picture's own background blurred), hold the picture to see the
  original, and turn on *Crop to subject* to trim the empty space around it. **Copy** puts it on the clipboard;
  **Save** writes `name (no background).png` beside the picture and parks it on the ledge, to drag anywhere.
  With several pictures, the arrows under it go through them. It runs on this PC and uploads nothing; the
  first time, it downloads its model (about 440 MB) once.

## Choosing them

With the Kits page up, click its grid icon in the capsule again: it reads **Done** while you edit. The kits dim
and stop taking clicks: drag one onto another to move it there, click the **−** in its corner to take it out,
and click a dashed tile at the end to add that kit. **Kit Store**, the last tile, opens the store below.
**Done**, or turning the page, ends editing. With every kit off the page says so and offers **Add
kits**. Calendar, Focus mode, System stats and the window switcher are on to begin with. Saved in `HKCU\Software\breve\Widgets`.

## The Kit Store

The Kit Store lists every kit: under **Store** on the settings page, from
**Store** beside **Done** while editing the Kits page, or *Kit Store* in the launcher. Filter by
ledge, or **Added** for the ones that are on. Each says in a line what it does and anything it reaches beyond
Breve for, such as your location. Click one to put it on at the end of the Kits page, or to take it out.
Every kit is built into Breve; only Remove background downloads something, its model, the first time it runs. A kit with settings of its own has a gear in
its row: Calendar's first day of the week, Weather's units, Focus mode's chime and *Keep going* (each phase
starts the next by itself), and whether Stay Awake keeps the screen on too.

Some kits reach beyond the Kits page while they are on:

- Focus mode and Stay Awake add a line to the tray icon's menu to start or stop them, count down in the notch
  while they run, and say so when you rest on the top edge while they are paused.
- Lyrics shows the line being sung when you rest on the top edge, and a small **L** badge after the song's
  title in the Home player once it has found the words. Click the badge to open the lyrics beside the player;
  click it again to close them.
- **Checksum** has no card: it adds *Copy SHA-256* to the right-click menu of files on the ledge and in the
  stash. For several files it copies a line each, with the name after, as `sha256sum` writes them.
- **Window switcher** has no card either: while it is on, Alt+Tab opens the [window switcher](switcher.md) in
  place of Windows' own. On Linux it needs [a key binding](switcher.md#on-linux) of your desktop's.
- **Arrange windows** has no card: while it is on, hold Caps Lock and flick the pointer, or press an arrow, to put the
  window in front in a half, a third or a corner of the screen. See [Arrange windows](arrange.md).

## Good to know

- **Cleaner** only looks inside known cache folders and never uninstalls apps or touches documents. A big
  cache can take a while to scan: the card counts what it has looked at, and **Stop** ends the scan. If a
  folder is too big for the Recycle Bin, Windows asks before deleting it for good. Folders in use are skipped
  file by file; those it could not move are counted, not retried. On Linux it follows the FreeDesktop Trash, so a
  file cleaned from `~/.cache` can be restored from your file manager.
- **Spotless** stops keys, not the mouse. On Windows it holds the keyboard for at most the chosen time plus a
  couple of seconds, even if Breve stops responding; Ctrl+Alt+Delete still works. On Linux (Wayland) the black
  screen takes the keyboard from every app, but a compositor's own shortcuts, such as switching to another
  workspace, still work, and it covers every screen.
- **Magnify** shows a picture taken the moment you ask, so what moves on the screen stays still while the lens is
  up. On Wayland, the screen can only be read on compositors that allow it (Sway, Hyprland and other wlroots
  ones, COSMIC, KDE; not GNOME), the lens starts at the top centre of the primary display until the pointer
  moves, and Alt+Shift+M needs the desktop's GlobalShortcuts portal; on Sway bind `breve --do magnify` instead.
  `breve --do spotless` does the same for Spotless.

- **Copy text** reads on your PC and sends nothing anywhere. Windows does the reading, in the first of your
  Windows languages it can read; add a language in Settings › Time & language to read another. On Linux it needs
  [Tesseract](https://github.com/tesseract-ocr/tesseract), which your distribution packages as `tesseract` or
  `tesseract-ocr`, and reads English and up to three more of the languages installed with it. GNOME may ask
  whether Breve can take a screenshot. Where the desktop has no GlobalShortcuts portal (Sway), bind
  `breve --do copy-text`.
- The cards only measure while you are looking at them: the stats are sampled once a second and the weather is
  fetched while the Kits page is up, never in the background. The graphs start where you last left them. What a
  kit does beyond the Kits page, such as the emoji picker's shortcut, stays on while the kit is on.
- **Audio** lists the apps with sound open on your default output device, one row per app however many windows
  or tabs it plays from; Windows' own system sounds are left out. It is off until you turn it on. On Linux it
  needs `pactl` (PulseAudio's or PipeWire's) and lists apps playing on any output.
- **Weather** asks Windows where you are, so it is off until you turn it on. Windows needs *Location services*
  and *Let desktop apps access your location* on (Settings › Privacy & security › Location); if they are off the
  kit says so and clicking it opens that page. It shows the weather for your position, without a town name.
  Forecasts come from [Open-Meteo](https://open-meteo.com) (data CC BY 4.0), at most every 30 minutes,
  sending your position rounded to about a kilometre. Fahrenheit or Celsius follows your region's measurement
  system. On Linux Breve asks GeoClue, which on GNOME and KDE follows *Location Services* in the desktop's
  privacy settings; Fahrenheit follows a US, Liberian or Myanmar locale.
- **Stay Awake** is off until you turn it on in the settings. It asks Windows to stay awake the way a video
  player does, and lets go when its time is up, when you switch the kit off, or when Breve quits. Closing a
  laptop's lid or choosing *Sleep* still puts it to sleep. On Linux it asks logind, and the desktop's screen
  saver for the screen.
- **Lyrics** come from [LRCLIB](https://lrclib.net), a free, open lyrics database: Breve sends it the song's
  title and artist, and nothing else, once a song, when the Home player or the line at the top edge first shows
  it. Most songs have words timed to the music; for one with words but no times, the card spreads them over the
  song, so it is only roughly in step. A video's title is tidied up (*Official Video*, *VEVO*) before it's
  looked up.
- **Notifications** reads the notification center the way Windows' own widgets can. Windows may ask once whether
  Breve may read your notifications; if you refuse, the kit says so, and clicking it opens Settings › Privacy &
  security › Notifications. Nothing shows in the notch while Do not disturb is on, while an app is full screen,
  or for an app whose banners you turned off. Windows still shows its own banner too. On Linux Breve listens to
  the notifications apps send your desktop's notification server; one stays on the card after its popup times
  out, and leaves when you or its app close it.
- **AI stats** reads the transcripts Claude Code (`~/.claude/projects`) and Codex (`~/.codex/sessions`) keep on
  your computer, from the last 30 days; nothing about them is sent anywhere. Time counts the stretches you were
  working with an agent, leaving out pauses over five minutes. Costs are estimates at list prices from
  [LiteLLM's public price table](https://github.com/BerriAI/litellm), which Breve downloads at most once a day
  while the kits show; offline, it uses the last copy. It reads again when you turn to the kits, at most every
  30 seconds, and only what was added since.
- Focus mode's chime and message come from a timer set for the end of the session, so nothing ticks while the
  notch is folded. Quitting Breve stops the timer.
