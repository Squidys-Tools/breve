# The Kits page

Decisions behind [Kits](../user/kits.md). Each card is a [kit](kits.md) in
`src/kits/`, its rules in `crates/model` (`kits`, `calendar`, `focus`, `stats`, `stay_awake`,
`weather`, `lyrics`, `notifications`, `ai_stats`).

- **They live on a page of their own.** Every open notch has four pages, as Droppy's has: Home (the player
  only), the ledge, the kits and the settings (`src/island/pager.rs`, rules in `model::pager`), and the
  capsule always hangs under it, so there is always a way to another page. `OpenCause::page` picks the first:
  a drag, a drop or *Show ledge* is about the ledge, a look opens on Home, which is never empty.
- **The Kits page is a strip of columns, a page of four tiles at a time** (`src/kits/page.rs`, rules in
  `model::kit_grid`): a card takes 3, 4 or 5 grid columns of a 64 px pitch (184, 248, 312 px), whatever width
  it asks for, so tiles line up without a card's own number deciding the notch's shape. A lineup that fits in 8
  grid columns sits side by side; a longer one stacks two tiles to a column, top then bottom, in lineup order,
  and the columns run on to the right, so what you drag is what you read. A column is as wide as its widest
  tile. The page grows to fit two columns, four tiles, and past that the strip turns a whole page at a time
  (`src/kits/strip.rs`), with a dot for each page under the tiles. Every page is as wide as the widest, so
  turning doesn't change the notch's size. A swipe turns one page however far it runs, a mouse wheel's notch
  turns one, and a click on a dot turns to its page; the strip springs to the page and is never left part
  way, as a free scroll would leave it. A swipe that turned the strip keeps the rest of itself, so it can't
  run on into the island's next page; one with no page left its way turns the island's page instead. A card's
  own list keeps the vertical wheel it scrolls by (`keep_wheel` in `src/kits/page.rs`). Turning to it springs a
  reveal from 0 that staggers the tiles in; edit mode is a second spring that dims the cards and grows the
  badges. Editing covers each card so a press drags it (GPUI's `on_drag`) instead of using it, and it ends
  whenever the page is turned away from. Each page has its own size, so the open notch's width comes from
  `size_for` as its height does, and `retarget` springs both.
- **Edit lives in the capsule.** The page has no header strip: pressing the Kits button while its page is up
  toggles editing, and the button reads *Done* until it ends. A strip for one pill cost a quarter of a
  one-row page's height, and widening the capsule's glass pane for a button beside it touches every backend.
  The Kit Store is the last tile while editing. Dragging a tile to another page is not supported.
- **The page capsule hangs below the notch, outside it.** The window grows by a strip under the notch for it,
  sprung out from under the notch and back, and its region and compositor glass take a second rounded pane
  (`win32::Capsule`, `Backdrop::capsule`). The window takes a new size a frame after it is asked for, so the
  frame records which strip each window height was made with and splits the drawn frame by the size it has.
- **A swipe turns one page.** Windows delivers a touchpad's two-finger swipe as horizontal wheel messages, as it
  does a tilt wheel and Shift with the wheel, so GPUI sees scroll deltas with no gesture phases. `model::pager`'s
  `Swipe` turns once a sideways scroll travels 30 px and ignores the rest until the scrolling pauses for 250 ms.
  The ledge's chips and the Kits page's strip take the swipe while they have a page of their own that way
  (`model::pages`, `src/paging.rs`). The vertical wheel never turns the page.
- **Nothing runs off screen.** A card books its next redraw (the stats' next sample, the countdown's next
  second) from its own render as a `Booking`, and the callback redraws only while the island says the Kits page shows.
  The weather fetches from its render when one is due, so a retry waits for the next look. Off screen, the page
  costs nothing; opened again, its render books the next round. The exceptions are Focus mode's and Stay
  Awake's ends: a single timer for the moment each is due, cancelled by a generation counter, so they end even
  with the open notch folded. Switching either off stops it.
- **Card motion reads the clock.** GPUI's `with_animation` has no window access from a card, so Stay Awake uses it
  only to ask for frames while something moves; the card works out where its motion is from `Instant::now()`
  against the rules in `model::stay_awake::motion`. Nothing is drawn once it settles.
- **The network speed counts hardware only.** Filter drivers, virtual switches, VPN tunnels and bridges report
  the bytes of the card under them again, so Windows counts interfaces flagged as hardware and not as filters,
  and Linux those with a `device` under `/sys/class/net`. A VPN's traffic still counts once, on the card it
  leaves through; traffic between the machine and its own VMs doesn't.
- **Stay Awake is a power request**, not `SetThreadExecutionState`, which belongs to a thread and would need one
  kept alive. The request (system and display required) is held only while on: pausing, stopping, switching the
  kit off and quitting all close it. Like a video player's, it doesn't stop lid close or Sleep.
- **Weather has no key and no town.** Open-Meteo needs no account, so there is nothing to ship or leak, and it
  has no reverse geocoding, so the card says *My location*. The position comes from Windows' Geolocator on a
  thread of its own (it blocks), rounded to two decimals before it leaves the PC. Windows refusing it is told
  apart from it failing, so the card can send you to the setting that fixes it.
- **Audio listens, it never polls.** Its thread (`win32::mixer`) starts the first time the notch opens with the
  card in the lineup, or when the card is switched on, and stops when it is switched off; between events it costs nothing. Its changes carry
  an event-context GUID, so their echoes are dropped and only other apps' changes come back. It follows a new
  default output device when the open notch next opens, not while it is open.
- **Lyrics keep their own copy of what plays.** Every kit hears each media event (`Kit::media`), on or
  off, so one switched on mid-song knows the song. The lyrics card, the player's badge and its pane look a
  song up from their render, and book one redraw for when the next line starts; a seek or a pause drops that
  booking. The column glides to a new line from `Kit::step`, on the first frame past the line's start,
  whatever drew it: the player's level bars redraw often, so the booked redraw is seldom the first. A search
  answers with several recordings of a title, so the one nearest the track's length wins.
- **Notifications watch a folder, not an event.** `UserNotificationListener` reads the notification center
  without package identity, but its `NotificationChanged` event needs one (it fails with *Element not found*).
  Windows writes `%LOCALAPPDATA%\Microsoft\Windows\Notifications\wpndatabase.db` whenever one comes or goes, so
  `win32::notifications` waits on that folder with `FindFirstChangeNotification`, lets a burst settle, and reads
  the list again. Nothing runs between changes. The watch starts at launch (`Kit::launched`), not when the
  Kits page first shows, so a notification reaches the notch before the page was ever turned to. The notch follows
  Windows' own rules for showing a banner: the global toasts switch, the app's `ShowBanner`, Do not disturb,
  and `SHQueryUserNotificationState` for full screen and presentations. That last one does not see Do not
  disturb on Windows 11, so it is read from the quiet-hours profile Windows keeps in the registry's CloudStore
  (`model::notifications::do_not_disturb`).
- **AI stats read transcripts, append-only.** Claude Code and Codex write JSON lines; a scan reads each file
  changed in the last 30 days from where the last scan stopped (`kits/ai_stats/scan.rs`), on a short-lived
  thread, so after a first read of a few hundred MB only new lines are parsed. Claude repeats a reply's usage on
  several lines, so usage counts once per message id. The ledger keeps tokens by day, agent and model, and
  prices them only when a report is made, so a price table that arrives later still prices what was read.
  Prices are LiteLLM's table, as T3 Code and ccusage use, fetched on the reading thread at most daily and kept
  trimmed to Anthropic's and OpenAI's models (`kits/ai_stats/prices.rs`); Claude's prices built into
  `model::ai_stats` stand in before the first fetch. A model neither knows counts tokens but no cost.
- **The lineup is one registry string**, read when the island starts and written by the settings page, which
  hands the island the new lineup (`settings::Effect::Lineup`) rather than having it read the registry again.
