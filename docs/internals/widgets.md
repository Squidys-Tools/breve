# Shelf widgets

Decisions behind [Shelf widgets](../user/widgets.md). Each widget is a [droplet](droplets.md) in
`src/droplets/`, its rules in `crates/model` (`droplets`, `calendar`, `pomodoro`, `stats`, `stay_awake`,
`weather`, `lyrics`, `notifications`, `ai_stats`).

- **They live on a page of their own.** Every open tray has four pages, as Droppy's has: Home (the player
  only), the shelf, the widgets and the settings (`src/island/pager.rs`, rules in `model::pager`), and the
  capsule always hangs under it, so there is always a way to another page. `TrayCause::page` picks the first:
  a drag, a drop or *Show shelf* is about the shelf, a look opens on Home, which is never empty.
- **The Widgets page is a wrapped grid** (`src/droplets/page.rs`, rules in `model::widget_grid`): tiles in rows
  no wider than 700 px, evened out, so the tray never grows past a monitor the way one row of six did. Turning
  to it springs a reveal from 0 that staggers the tiles in; edit mode is a second spring that dims the cards and
  grows the badges. Editing covers each card so a press drags it (GPUI's `on_drag`) instead of using it, and it
  ends whenever the page is turned away from. Each page has its own
  size, so the tray's width comes from `size_for` as its height does, and `retarget` springs both.
- **The page capsule hangs below the notch, outside it.** The window grows by a strip under the notch for it,
  sprung out from under the notch and back, and its region and compositor glass take a second rounded pane
  (`win32::Capsule`, `Backdrop::capsule`). The window takes a new size a frame after it is asked for, so the
  frame records which strip each window height was made with and splits the drawn frame by the size it has.
- **A swipe turns one page.** Windows delivers a touchpad's two-finger swipe as horizontal wheel messages, as it
  does a tilt wheel and Shift with the wheel, so GPUI sees scroll deltas with no gesture phases. `model::pager`'s
  `Swipe` turns once a sideways scroll travels 30 px and ignores the rest until the scrolling pauses for 250 ms.
  The chips take the swipe while they can still scroll that way. The vertical wheel never turns the page.
- **Nothing runs off screen.** A card books its next redraw (the stats' next sample, the countdown's next
  second) from its own render as a `Booking`, and the callback redraws only while the island says the Widgets page shows.
  The weather fetches from its render when one is due, so a retry waits for the next look. Off screen, the page
  costs nothing; opened again, its render books the next round. The exceptions are the Pomodoro's and Stay
  Awake's ends: a single timer for the moment each is due, cancelled by a generation counter, so they end even
  with the tray folded. Switching either off stops it.
- **Card motion reads the clock.** GPUI's `with_animation` has no window access from a card, so Stay Awake uses it
  only to ask for frames while something moves; the card works out where its motion is from `Instant::now()`
  against the rules in `model::stay_awake::motion`. Nothing is drawn once it settles.
- **Stay Awake is a power request**, not `SetThreadExecutionState`, which belongs to a thread and would need one
  kept alive. The request (system and display required) is held only while on: pausing, stopping, switching the
  droplet off and quitting all close it. Like a video player's, it doesn't stop lid close or Sleep.
- **Weather has no key and no town.** Open-Meteo needs no account, so there is nothing to ship or leak, and it
  has no reverse geocoding, so the card says *My location*. The position comes from Windows' Geolocator on a
  thread of its own (it blocks), rounded to two decimals before it leaves the PC. Windows refusing it is told
  apart from it failing, so the card can send you to the setting that fixes it.
- **Audio listens, it never polls.** Its thread (`win32::mixer`) starts the first time the tray opens with the
  card in the lineup, or when the card is switched on, and stops when it is switched off; between events it costs nothing. Its changes carry
  an event-context GUID, so their echoes are dropped and only other apps' changes come back. It follows a new
  default output device when the tray next opens, not while it is open.
- **Lyrics keep their own copy of what plays.** Every droplet hears each media event (`Droplet::media`), on or
  off, so one switched on mid-song knows the song. The lyrics card, the player's badge and its pane look a
  song up from their render, and book one redraw for when the next line starts; a seek or a pause drops that
  booking. The column glides to a new line from `Droplet::step`, on the first frame past the line's start,
  whatever drew it: the player's level bars redraw often, so the booked redraw is seldom the first. A search
  answers with several recordings of a title, so the one nearest the track's length wins.
- **Notifications watch a folder, not an event.** `UserNotificationListener` reads the notification center
  without package identity, but its `NotificationChanged` event needs one (it fails with *Element not found*).
  Windows writes `%LOCALAPPDATA%\Microsoft\Windows\Notifications\wpndatabase.db` whenever one comes or goes, so
  `win32::notifications` waits on that folder with `FindFirstChangeNotification`, lets a burst settle, and reads
  the list again. Nothing runs between changes. The watch starts at launch (`Droplet::launched`), not when the
  Widgets page first shows, so a notification reaches the notch before the page was ever turned to. The notch follows
  Windows' own rules for showing a banner: the global toasts switch, the app's `ShowBanner`, Do not disturb,
  and `SHQueryUserNotificationState` for full screen and presentations. That last one does not see Do not
  disturb on Windows 11, so it is read from the quiet-hours profile Windows keeps in the registry's CloudStore
  (`model::notifications::do_not_disturb`).
- **AI stats read transcripts, append-only.** Claude Code and Codex write JSON lines; a scan reads each file
  changed in the last 30 days from where the last scan stopped (`droplets/ai_stats/scan.rs`), on a short-lived
  thread, so after a first read of a few hundred MB only new lines are parsed. Claude repeats a reply's usage on
  several lines, so usage counts once per message id. Prices are a table in `model::ai_stats`, longest
  model-name prefix first; a model it doesn't know counts tokens but no cost.
- **The lineup is one registry string**, read when the island starts and written by the settings page, which
  hands the island the new lineup (`settings::Effect::Lineup`) rather than having it read the registry again.
