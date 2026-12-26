# Not done / known gaps

Keep this honest: remove a gap you close, add one you find and leave.

- **Linux.** On X11 (GNOME through XWayland, X sessions) the island hangs from the very top of the first
  display, where GNOME's top bar also is (GPUI's X11 displays have no work area), and has no glass and no
  clipboard history; it is tested under Xvfb with Openbox only, not GNOME. Everywhere there is no jiggle, since Wayland shows no app a drag outside its own windows. The notch
  still reveals over a fullscreen app on GNOME unless the app is an X11 one, and on KDE before Plasma 6.8 unless breve was
  installed from a package; elsewhere a focused
  fullscreen app keeps it away on every display, not only its own. The notch's right-click menu opens under the notch rather than at the pointer. The tray icon's native
  menu leaves out the kits' lines. A file dragged off the ledge stays on it, since Wayland never says whether
  the target took it. On Wayland the stash and the floating player can't be dragged to another display.
  Escape folding the open notch, and typing in breve's menu and palettes, are tested on Sway, labwc and Xvfb with
  Openbox, not on KDE, Hyprland or GNOME (where XWayland hears Escape only while an X11 app is in front). On Wayland
  Escape folds nothing once another key has given the keyboard back. A palette opened over the open notch shows
  under it, and closes when Sway's focus follows the mouse to another window; on Sway a click elsewhere closes neither
  a palette nor Quick convert's ring, only Escape does. After a click that resizes the notch, a second one before the
  pointer moves lands where the pointer was in the old size (seen on Sway: *Edit*, then *Done*, turned to the ledge).
  The settings page offers only what works there (`Setting::is_available`); each port turns its own setting back
  on. There is no share sheet to call; LocalSend stands in. Quick convert's shortcut can't read a file manager's selection, so it takes the
  copied files, which GNOME hides too; its ring opens at the top of the screen when the pointer is on another
  display than the one the compositor opens windows on, and on GNOME where XWayland last saw the pointer. Its menu
  entries were tested in Dolphin, GNOME Files, Nemo, Thunar and PCManFM-Qt on a headless Sway, its shortcut only as
  `breve --do quick-convert`.
  The packages are for x86_64 and
  glibc 2.39 or newer, and unsigned: breve's own pacman repository asks pacman to trust it as it is. apt, dnf and zypper have no
  repository to find a newer one in; only breve's own check does. They were
  installed and updated for real on Ubuntu only: on Fedora, openSUSE and Arch the update's command was tried on a
  small stand-in package in containers, and the password prompt on no desktop. The
  Notifications kit lists only what arrived while it was on, and hears ids only from the notification server that
  was running when it started (a server started later is heard as nothing); there is no Do not disturb, so a
  notification passes through the notch while the server keeps quiet. Stay Awake keeps the screen on only where
  the idle daemon honours `org.freedesktop.ScreenSaver` (KDE, GNOME, hypridle; not swayidle). Weather's GeoClue
  refuses an app no agent vouches for, so on Sway and other desktops without one it reads *Location is off*, and
  clicking it opens nothing. The Audio kit lists every app's stream, not only those on the default output. These
  four, the downloads glance and the Focus chime were tested against stand-in logind, ScreenSaver, GeoClue and
  notification services and a headless PulseAudio, not a real desktop. Clipboard history needs `ext-data-control` or `wlr-data-control` (wlroots compositors,
  KDE; not GNOME), gets its Ctrl+Alt+V only through the desktop's GlobalShortcuts portal (tested against a
  stand-in portal, not KDE, GNOME or Hyprland) or a compositor binding of `breve --do clipboard`, and puts an
  entry back without pasting it. It never knows which app copied. Glass depends on the desktop
  ([Glass](glass.md)): none under XWayland (GNOME) or X11, and on Sway and labwc none
  behind the stash or the floating player. The lens takes the notch to be at
  the very top of its output, so under a bar it shows what is a bar's height higher. Tested on headless Sway 1.12 and
  niri 26.04; KDE's, Hyprland's and COSMIC's blur, and rotated outputs, are not. The switcher's cards have pictures
  only where the compositor copies single windows (not niri), tested on Sway and labwc. On KDE the switching, and
  the packages' permission, were tested on KWin 6.6 and 6.8 without a graphics card; KWin takes pictures only with one, so
  the cards' and the lens's were tested against a stand-in for its screenshots. The Alt+Tab binding in KDE's own
  settings wasn't.
  A launcher shortcut changed in breve's settings never reaches the portal, which keeps the keys it first
  offered. An app's or command's own shortcut was tested against the same stand-in portal; if you pick other keys for
  it in the desktop's dialog, the launcher still shows the ones breve asked for. An app whose windows go by another id
  than its `.desktop` file's name is opened again rather than brought forward. The launcher reads the desktop's icon theme once, so a theme changed while breve runs shows
  after a restart (and app icons already cached keep their old look). The emoji picker copies rather than types, and shows emoji in
  colour only where Noto Color Emoji is installed.
  The volume HUD needs `pactl`
  (PulseAudio's or PipeWire's) and also shows changes made by other apps; there is no lock-key
  HUD. The brightness HUD follows the kernel's backlight, so not an external monitor's, and hasn't been run on a
  machine with one. Battery, power-saver and Bluetooth glances are tested against stand-in UPower,
  power-profiles-daemon and BlueZ services, not real hardware. The sound switcher was tried on PulseAudio's stand-in
  sinks, not real devices or PipeWire, and picks after a pause, since letting go of its keys can't be seen.
- **LocalSend.** Tried both ways on Linux against LocalSend's command-line app (1.19.2), its PIN against a stand-in
  written from the protocol; not against the app on a phone, nor from Windows. When the other side cancels, breve learns
  it only at the end of the file being sent. Devices with encryption off, on another port or outside our /24 aren't found.
  Receiving has no PIN, is IPv4 only, and a file that was coming in when breve is killed or crashes stays, cut short. Windows'
  firewall prompt is untried.
- **Blip.** Files go in by the `--file` option of its app (1.2.9), which its `--help` lists but nothing documents, so an
  update could drop it. Tried on Linux up to Blip's sign-in window; not signed in, from Flatpak's sandbox, nor on Windows.
  Flathub's Blip sees only the home folder, `/media`, `/run/media` and `/mnt`, so files elsewhere can't be sent. A Blip that
  isn't there or doesn't start is only logged.
- **Lock screen** (Linux, `breve --lock`). Compositors with `ext-session-lock-v1` only (Sway, Hyprland, niri,
  river, labwc, COSMIC); not GNOME or KDE. Tested live on a headless Sway with one and two outputs, one of them
  scaled, and a fake MPRIS player; not on real hardware, other compositors, a laptop lid, fingerprint or other
  PAM prompts (only the password is answered), or a keyboard layout besides US. Starting it from the tray icon's
  menu, `--do lock` and logind's `Lock` signal (tested against a stand-in logind, not a real one) all work; a
  suspend isn't a trigger (breve takes no logind inhibitor, so the screen may not be covered before sleep). The player shows only its card (no lyrics, queue or Pomodoro and Stay Awake
  cards, which Droppy's lock screen has); the file dialog behind *Choose…* is GPUI's (the desktop portal) and was not exercised on the headless
  Sway here, a video costs about half a core on two screens while playing and has no sound, a gradient
  doesn't animate, and the dimming is one strength for the whole screen; the clock is 24-hour and English; the pointer is the compositor's default. The password is overwritten
  in memory once checked or cleared, but not kept out of swap, and PAM's own copy is PAM's to wipe. If breve dies while locked the session stays
  locked, as the protocol says; another locker (or `breve --lock` from a VT) takes over.
- **Cleaner, Spotless, Magnify.** The Windows side is compiled and unit tested, not run on a real desktop: the
  keyboard hook, the Recycle Bin move and the GDI capture. Cleaner lists known cache folders only: no app
  uninstall or leftovers, and no sizes while it cleans. Spotless on Wayland leaves compositor shortcuts working.
  Magnify's glass is not yet seen on Windows. It is a frozen picture, not live, with no pass-through mode that keeps clicks for the app below; on Wayland
  it opens at the top centre of the primary display, and its picture and zoom are untested with scroll and pointer
  input there. Wayland capture is tested on wlroots only.
- **Copy text.** On Windows the reading is tested on a CI runner; the held screen, the drag and the focus going back
  are not yet tried on a desktop. On Linux it was used on headless Sway (two displays, one at 150%), labwc, X11,
  GNOME Shell 46 with its own portal, and KWin 6.6 with a stand-in for the picture, which KWin takes only with a
  graphics card. A picture's *Copy text* waits for Linux to
  have the ledge's right-click menu. No PDFs, QR codes or picking the language, and text at an angle comes out poorly.
  Windows' reader leaves out what stands alone: braces and numbers get a second try beside a word
  (`screen_text/alone.rs`), but a lone letter, or a drag over one number and nothing else, is still missed.
  Tesseract sometimes reads an underscore in code as a space. With *Glance* off, nothing says that it copied or why it couldn't.
- **Jiggle.** Real jiggle thresholds are untuned (tested only with synthetic input). The ledge takes files only,
  by choice: a jiggled text or link drag still opens the stash (the hook can't tell what is being dragged), the
  drop target refuses the payload at once, the stash closes itself, and further jiggles of that drag are ignored
  until the button is released.
- **Arrange windows.** The ring in clear glass is seen only on headless Sway, with the key and the window played by a
  script. On Linux only on X11 and KDE's Wayland: elsewhere Wayland lets no app move another's windows, and
  the ways round that (Sway's and Hyprland's own sockets) aren't built. On KDE the window in front loses the focus while the
  key is held, which closes its menus. Tested on KWin 6.6 and 6.7 without a graphics card, so not the blur behind the
  ring, on two screens at 100% and 150%; not on Plasma 6.8, a whole Plasma desktop with panels, or a real keyboard. Under XWayland (GNOME) it reaches X11 apps only. X11
  tells one work area for all monitors, so a panel between two may be covered, and no desktop's accent colour is
  read there. A desktop with no compositor gets no ring, since the veil would be black; the keys still work. Tested on Xfwm with monitors split by
  RandR, and on a 100% Windows display; not between Windows monitors of different scales.
- **Displays.** Multi-monitor and non-100% DPI are handled in code (scale factor, the notch anchors to the monitor
  it opens on, the stash opens on the pointer's monitor at its scale) but only tested on one 100% display. A
  stash on a monitor of another DPI relies on GPUI's DPI-change handling, then is put back to its own size and
  place; that hand-off is untested. The notch hangs from the primary monitor again when the displays change, but
  only a resolution change was checked live: a monitor plugged in or out, a new primary monitor and a scale change
  were not.
- **Top edge.** Reaching the top edge above the notch reveals it over a maximized app's own controls at the top
  (tabs, a title bar). Fullscreen is only detected as a window covering the monitor, so exclusive-mode games are
  untested. A taskbar docked at the top is not handled.
- **Glass.** The fill, ears and rim are matched to Droppy's screenshots by sampling them, and compared over a
  vivid blue and a purple backdrop, not side by side with Droppy itself. The page capsule's and the controls' glass
  are drawn after stills of iOS and macOS by eye, and have been seen running on Linux only, as has the
  window switcher's highlight, which lies over DWM's thumbnails on Windows. The live glass rests on undocumented dwmapi
  ordinals, tested on build 26300 only: another build could accept them and draw nothing (one other project reports
  that), and nothing detects it; `BREVE_GLASS=host` is the way out. No luminosity layer. The lens (the open notch's
  refraction) shows what was behind the notch as it opened unless *Live glass* is on. A live lens skips frames
  that report no change and slows to 10 a second once the screen holds still, but only where Windows reports
  changes (Windows 11 24H2); elsewhere it costs GPU for as long as the notch is open, and CPU and GPU for as
  long as a floating player is out, even over a still desktop. For a moment after it opens the player's lens
  shows the screen as it was. On a CI runner (build 26100) the capture starts and reports frames only as what is
  behind changes; how the lens looks there, and what following at 30 a second costs, are unmeasured.
  *Frosted* adds no blur to the host backdrop (`BREVE_GLASS=host`), only its denser tint. The lenses are untested on a second monitor and at scales other
  than 100%. Not verified: Windows 10
  (falls back to acrylic with square corners), behaviour with "Transparency effects" turned off, and light
  backdrops.
- **Update signature.** A nightly is signed with Ed25519 only, which a large enough quantum computer could forge. A
  second ML-DSA or SLH-DSA signature needs its own key, and its public half in the builds installed before the old
  key is given up.
- **Commands.** `breve --do` reaches the tray icon's menu, the notch's pages and the settings, not yet a kit's own
  menu lines and cards, a chip's right-click menu, the stash's tiles or putting it away, or Transform.
  It says only whether the command was taken, not what the island shows.
- **Motion.** Resizing a window every frame is not profiled, and the window trails the spring by a frame. No
  tearing showed in sampled frames, but it was not measured at speed.
- **Chips.** A chip's picture is fetched once, when it is parked; a file edited while on the ledge keeps its old
  thumbnail. Until the picture arrives, or if the shell has none, the chip shows an extension badge. A PDF's chip
  shows its first page only once pdfium has been downloaded (by the Transform panel or *Convert* on a PDF);
  before that it has the shell's icon.
- **Zip.** A zip's or an extraction's progress shows only as a glance; with those off, only a failure
  shows (as a HUD), not why it failed (that goes to stderr). Quitting waits 3 s at most for a running job to
  delete what it half-made; a slower disk can be left with the partial zip or folder. Extraction refuses a zip
  that says it is larger than the free space, or holds more than it says; one that just fits still fills the disk.
- **Selection.** Chips are picked with Ctrl- and Shift-click only: no Ctrl+A (the island never takes the keys)
  and no dragging a box around them. The stash has no *Extract here* or *New folder with selection*.
- **Open notch.** A file dragged straight into a notch already opened by a click keeps the player on screen until it
  lands. The drop lands anywhere on the open notch.
- **Stash.** Droppy's stash settings are not copied. A hidden stash shows nothing on screen until the next
  jiggle or *Show stash*. The rename field draws no blinking caret (nothing repaints at idle), can't be clicked
  to place the caret, and shows the end of a long name while typing there rather than scrolling. The ledge still
  has no rename: the island never takes focus. After the share sheet closes, the stash or island it was opened
  over keeps the foreground until you click elsewhere.
- **Now Playing.** The level bars read the default output device, so a player routed to another output (per-app
  output in Sound settings) shows resting bars. Its art is fetched on every properties change, not cached by
  track. Two sessions of one app (two browser tabs) are told apart by their order, so a tab closing can move a
  switch to its neighbour. Not checked on the desktop yet: apps that report art late or not at all, and an app that
  never answers a button. Shuffle and repeat are built against the shared session's and MPRIS's documented
  properties and not yet tried with Spotify on the desktop. Spotify's like button and queue need its Web API,
  whose apps outside its quota take five users each; breve doesn't sign in to it.
- **Floating player.** No lyrics (they are on the Kits page and beside the notch's player only), *Playing
  Next* queue or motion art, as Droppy's has: the media session Windows shares tells neither of the last two. It stays up over a fullscreen app, and a swipe skips only from a touchpad
  and not over its buttons. Dragged to a monitor of another DPI, it relies on GPUI's DPI-change handling as the
  stash does; untested. The open notch's button shows whether it is out as of the open notch's last redraw. Dragging it
  back onto the notch doesn't put it away; its cross does.
- **File search.** Checked on a GitHub Windows runner (`e2e-files.ps1`, on NTFS and exFAT) and on a headless Sway, not on a
  real desktop of either; *Add folder…* needs the system's folder dialog and was not run. Telling USB, card and network
  drives from the computer's own was not tried with such drives. A drive without a change journal (exFAT, a network share)
  is caught up with folder by folder, which over a slow network takes as long as it takes. A file written in place keeps
  its old place in the results until its folder changes. How often a file was opened only reorders the files found by
  name, so it can't bring in one the names alone left out. Nothing inside files is searched. Video pictures on Linux need
  one of the desktop's own thumbnailers. A PDF shows its page once pdfium has been downloaded, which looking at the first
  one does.
- **Snippets.** On Windows, expanding is checked on a GitHub runner (`e2e-snippets.ps1 -Apps`: Edge, a page with a
  chat-like box, a console, Windows Terminal, Notepad), not in Office or a real chat app, nor with a keyboard layout
  besides US. A long snippet borrows the clipboard,
  and an app that takes over half a second to paste gets what was there before. Windows hides keys typed into an app
  run as administrator, so nothing expands there, and password boxes aren't told apart. A keyword typed with an IME or a
  dead key isn't seen. On Linux only compositors with `input-method-v2` expand (not GNOME, KDE or X11), and only in apps
  that report the text around the caret (GTK does, terminals and Chromium don't; tested in GNOME Text Editor, foot and
  Chromium 159 on a headless Sway). The import and export file dialogs were not run there. Raycast's `{selection}`, `{calculator}`, `{browser-tab}` and a
  date's `locale` aren't known, dates are in English, and its snippets' tags and pins have no place here.
- **Clipboard history.** If another app holds Ctrl+Alt+V the palette can't open (logged), and the hotkey can't be
  changed. Paste sends Shift+Insert to PuTTY and KiTTY and Ctrl+V to everything else, so a terminal that
  pastes only on Ctrl+Shift+V gets nothing (the entry is still on the clipboard). Rich text and HTML are kept as
  plain text. The cap counts entries, not bytes, so a long history of big images kept forever can grow large. The
  palette lists the newest 100 matches. The day sections ignore a clock change to or from daylight saving within
  the week. Link previews: a page that builds its tags in script, serves them only to a browser's user agent,
  or puts them past the first megabyte shows none. The query screen is a heuristic: some plain links are refused
  with the site's icon alone, while a credential whose shape it doesn't recognise can still be opened. A page
  unreachable when first selected is asked again next run. Tested on one 100% display only. Site icons: an
  SVG-only icon isn't drawn; a site unreachable or busy when first shown
  is asked again next run, not sooner; a name can still re-resolve to a private address between the check and
  WinHTTP's own lookup; and *Clear unpinned* leaves the kept icons, which name the sites copied.
- **HUDs.** Brightness shows only for displays whose driver reports to WMI (a laptop's own panel, not an external
  monitor), and next to Windows' own brightness flyout. Volume keys that a keyboard's own software handles
  without sending the standard key codes don't reach breve, and with no output device a volume key does nothing.
  The volume HUD shows over a fullscreen video or game, since the key was taken from Windows, and so does the lock
  HUD. The Energy Saver HUD is untested before Windows 11 24H2 (where Battery Saver stands in), and a low battery
  and Energy Saver coming on more than a second apart show as two HUDs. A remapper whose hook runs after breve's
  and swallows Caps Lock or Num Lock still gets a lock HUD for a toggle that never happened, and with Windows set
  to turn Caps Lock off with Shift, Caps Lock pressed while on says Off and Shift turning it off shows nothing. No
  Scroll Lock, keyboard backlight or device HUDs yet. The sound switcher lists only outputs that are on, so paired
  headphones have to be connected before they show; it doesn't switch the microphone, and an app given an output of its
  own in Windows keeps it. On Windows, letting go of its keys to
  pick and a headset's battery in its list haven't been tried on a PC.
- **Glance.** Only the Downloads folder is watched, so a download saved elsewhere doesn't show, and a
  file any app writes there as `.part` or `.crdownload` counts as a download. Earbuds' battery changes are
  followed with a `DeviceWatcher`, and models are recognised by product id; neither is checked with real
  Bluetooth devices yet, and Apple's product ids in the catalog come from public research, not from a device.
  Every headset shows its shape's generic picture: no model has one of its own yet, and breve doesn't download
  per-model pictures. Each bud's battery is read only for
  AirPods and Beats, from their broadcasts, and that parser is checked against the published format, not a
  real pair; other makers' own protocols aren't read. A Bluetooth LE device has no class, so it's shaped by its
  name alone. No timers, calls or coding agents yet.
- **Window switcher.** Tried by hand on one Windows desktop; the kept pictures of minimized windows and the rule
  that leaves out unseeable windows were checked on a CI runner with probe windows only (`e2e-switcher.ps1`). A window minimized and never in front
  since breve started shows its icon, and a kept picture is as old as the last time its window was in front. A
  window an app hides some other way (behind others, or shown but empty) is still offered. The hook can't read
  keys typed into an elevated window, so Windows' own Alt+Tab opens over one. No Win+Tab, no per-desktop or
  per-monitor filtering, no grouping by app. On Linux it was checked
  on a headless Sway with synthetic keys only: no live or kept pictures (they need a compositor's window capture),
  nothing on GNOME, KDE or X11, and Caps Lock remapped to Escape doesn't cancel it. The taskbar hover previews and the notch's
  window shelf, designed beside it, are not built.
- **Kits.** Weather is untested with Windows' location on (only the *location is off* card was seen
  live) and shows no town name. The calendar has no events and its month and day names are English. The stats'
  graphs hold only what was sampled while the Kits page was up. Focus mode's end shows as a glance,
  so with *Glance* off only the chime says so; quitting breve forgets a running timer. The Kits
  page's grid wraps at 700 px whatever the monitor, so all nine on make an open notch about 720 px wide. Audio is
  untested on the live desktop; it shows the default output device only, follows a change of it only when the
  Kits page next shows, leaves out system sounds, and its slider stops following a drag that leaves the
  slider's row. Stay Awake forgets a running stay when breve quits, and a stay running out, or the kit
  switched off while on, wasn't checked live. Lyrics come from LRCLIB only and follow the position the app
  reports, line by line: LRCLIB seldom times single words, so there is no word-by-word fill, and GPUI can't blur
  text, so the lines to come fade by opacity alone, and a song looked up while LRCLIB was unreachable is asked again only when the Kits page next
  shows. Notifications show toasts' text and their app's icon, not their pictures or buttons; when several
  arrive at once the notch shows the newest, and while Do not disturb or a Focus session is on it shows
  nothing, even from the apps they allow through. Windows writes its notification database about two seconds
  after a notification arrives, so the notch shows it that much after Windows' own banner. Asking for access
  the first time (on a PC that never answered) wasn't checked live. AI stats know Claude Code and Codex only,
  price every token at the base rate (LiteLLM's long-context and fast-mode tiers aren't applied), and count days by the PC's current UTC offset; a forked Codex session was never
  seen, so history it copies from its parent may count twice. The first read after breve starts parses the
  whole month (2 GB took 2 s warm, 19 s from a cold disk). Remove background takes about 20 s a picture on four
  cores, holds about 1.5 GB while it works, and was run on Linux only (a headless Sway); its Copy puts a 32-bit
  `CF_DIB` on Windows' clipboard, whose transparency some apps ignore (Save keeps it). Fur against a busy
  background can keep a faint rim of it.
- **Pages.** Home is only the player: kits can't be pinned beside it as Droppy allows. With the
  acrylic fallback (before
  Windows 11) the gap between the notch and its page capsule is glass too and takes clicks, since that glass
  fills the whole window. A swipe turns the page once it has travelled, rather than following the fingers.
- **Transform.** ImageMagick's and oxipng's builds link the Visual C++ runtime (`vcruntime140.dll`,
  `vcomp140.dll`), so a PC without it can't run the image actions (FFmpeg and pdfium don't need it). Writing HEIC
  needs FFmpeg too. A video keeps its main picture and its sound: subtitles, data tracks and cover art are
  dropped. An animated GIF or WebP comes out as its first frame. On Linux the tools are their own Linux
  builds (FFmpeg 6.1.1 rather than 9.0.2, ImageMagick's AppImage), downloaded through the system's `curl`;
  their downloads and unpacking are tested, the conversions themselves only on Windows.
- **Compress PDF** leaves alone the pictures it can't re-encode without changing them: black-and-white scans
  (CCITT, JBIG2), JPEG 2000, CMYK that isn't an Adobe-style JPEG, pictures under 8 bits a component, image
  masks, and pictures with a colour-key mask. A PDF that is mostly text or vector art only has its structure
  packed (about a fifth smaller). A picture drawn through a shading or pattern, or from a content stream breve
  can't parse, is sized as if it filled the page, so it keeps more resolution than it needs. Only measured on
  PDFs of up to a few hundred pages; a PDF of thousands of pictures runs one ImageMagick per picture.
- **Frames on demand.** On Windows two things that wake a resting window were not tried on hardware: scrolling with a
  precision touchpad, and a graphics device lost while nothing draws. The idle numbers are from a virtual machine.
- **Calculator.** Raycast's weather, flight, travel-time and stock lookups need paid or keyed data services and
  aren't there; nor are airport codes (`time in JFK`) or places outside the zone database's cities and the
  calculator's own list of nicknames and countries.
- **Kits** are compiled into breve: there is no way to load one someone else built. Unlike Droppy's, none can
  show on the lock screen: Windows lets no app draw there, and on Linux the lock screen is breve's own and shows the player only. Options are switches and choices only, no text.
- **Updates.** Breve checks the signature on an update it installs itself. A first download, pacman and Scoop
  don't, and whoever can push to `main` can have an update signed. The check thread sleeps 4 hours at a time, so
  after the PC sleeps the next check can come late.
- **The setup installs to one place**, `%LOCALAPPDATA%\Programs\breve`, and only replaces a breve there. One put
  elsewhere by hand keeps running and keeps *Start with Windows* pointed at it, while Start and Installed apps
  move to the new one.
