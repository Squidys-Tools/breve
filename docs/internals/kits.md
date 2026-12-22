# Kits

Droppy's droplets are features you switch on and off one by one. breve's kits are the same idea, smaller:
a kit is a type implementing `Kit` (`src/kits/mod.rs`) and one line in its `CATALOG`. The cards on
the Kits page are the first kits; their own decisions are in [The Kits page](kit-page.md).

- **Compiled in, not loaded.** Droppy loads signed Swift bundles into its process. Rust has no stable ABI and
  a GPUI element can't cross a DLL boundary, and a WebAssembly runtime is the kind of always-on weight breve
  leaves out. So every kit is built into the exe, and adding one is a pull request. A loader for other
  people's kits is a layer on top of this, if it is ever wanted; nothing here assumes one.
- **The island owns them, it doesn't host views.** A kit is plain state in `island.kits`, never a GPUI
  entity of its own, for the reasons in [Features](features.md). All are made when the island starts, on or
  off, and live as long as it does; what the lineup decides is which ones hear `opened` and show their card.
  Switching one on in the settings calls `switched_on`, and off `switched_off`, which must stop whatever it
  started. A kit on at launch hears only `launched`, which most ignore: they start their work when the
  Kits page first shows (`shown`). One that must listen before that (notifications) starts there. Its own
  tasks can still reach it afterwards, so each guards them as it would anyway (Focus mode's generation
  counter).
- **Surfaces are optional methods.** The trait's methods all have defaults; a kit answers only the moments
  and surfaces it uses: a tile on the Kits page (`card`), options in a pane of the Store (`OPTIONS` in its
  catalog line, read back through `configure`), lines in the tray icon's menu (`menu`), a line in the peek
  (`peek`), a countdown among the Glance (`live`), lines in a file's right-click menu
  (`ledge_actions`), and a badge after the Home player's title with a pane it opens beside the player (`badge`,
  `pane`). `step` advances a kit's own motion each frame, as the island's springs are. The island's code for each surface asks every kit that is on, in lineup order, so a
  kit switched off leaves every surface without being told to. A new kind is a new method with a default of
  nothing, added with the first kit that needs it.
- **Glance are pulled.** A kit says what is running now (`live`); after every `update_kits`
  the island reconciles the countdowns with that answer. Pausing, ending or switching a kit off removes its
  countdown with no effect of its own, and a countdown can't be left behind.
- **Options are rules plus one registry value.** What an option can be is `model::kit_options`; the values are
  saved under `HKCU\Software\breve\Droplets` (the kits' first name), one string per kit id, holding only what differs from the
  defaults. An option's key and choice labels are saved names, so they follow the id's rule below.
- **One way in, effects back.** A kit's listeners and tasks reach it with `update_kit::<D>`, which finds
  it by type, says whether the Kits page is on screen, and applies the `Effect` it returns. `Effect` is the whole of
  what a kit may ask of the rest of breve, so a new ask is a new variant and a compile error until the
  island handles it.
- **The id is the saved name.** The lineup is saved as the kits' ids (`model::kits::Lineup`), in the
  registry value the kits row always used, so a saved row reads the same. An id is never renamed once it
  ships; a saved id this breve doesn't know is dropped.

## Kits that take the whole screen

Spotless, Magnify and Copy text cover displays with a transparent window of their own (`src/veil.rs`), because a kit
has no other surface that big. A veil is not the island: it takes the keyboard (Wayland's exclusive layer-shell
keyboard, a foreground popup on Windows) and is closed by dropping the sender its task holds, so a kit that
dies leaves no veil behind.

- **Spotless can't trap you.** The Windows hook (`WH_KEYBOARD_LL`, on its own thread) swallows keys only until
  the deadline plus a grace period, and passes everything if it can't take its lock: a stuck hook can't outlast
  the timer. Wayland needs no hook, since the veil owns the keyboard; its Esc count is shared with the hook's
  through one channel and the pure rules in `model::spotless`.
- **Magnify is a snapshot.** The screen is read once, before the veil exists, and the lens is drawn from that
  picture on the CPU (`model::magnify::render`) only when the pointer or wheel moves, so an idle lens costs
  nothing and the screen is never read again. Reading it live would need a capture session held open, which breaks
  the idle budget. Wayland gives no app the pointer position, so the lens starts at the top centre.
- **Magnify hides the pointer.** The glass marks where the pointer is, so the pointer itself would only cover the
  middle of what it magnifies. GPUI's `CursorStyle` has no hidden style: on Windows `os::screen::hide_pointer`
  counts the UI thread's cursor display count below zero, and on Linux the vendored `gpui_platform_linux` takes
  a flag (`hide_pointer`) that sets no cursor image on Enter and ignores the window's style. The view holds it for
  as long as it lives, so every way the glass closes shows the pointer again.
- **Magnify's glass** (`model::magnify`, its bending in `glass`) shows, at each pixel, the screen at `reach` from
  the pointer: an even zoom, then a band that squeezes the rest of the way up to the glass's line, so text streaks
  round it. Past the line the glass spills a little further, showing the screen a little further out under a soft
  haze, and fades into it with no edge. The shape started from how Droppy's lens bends a straight page edge, then
  was tuned by eye. Where the edge squeezes more than a screen pixel into one of the glass's, `render` averages
  across it (`BLEND` samples at most). The picture is `margin` wider than the glass on every side, for the spill.
- **Copy text uses the system's reader.** Windows has one built in (`Windows.Media.Ocr`), and Tesseract is packaged
  everywhere on Linux; either is a process or a call that is gone once the text is copied, so the kit costs nothing
  while it waits. `ocrs`, a reader in Rust that would have been the same on both, was tried on the same screenshots:
  slower, and it reads English letters only. Both readers answer with words and boxes, and everything after that is
  shared (`model::screen_text`), so a fix to the layout reaches both.
- **Tesseract runs on one thread.** Its OpenMP threads spin while they wait for each other, and on a busy machine a
  line of text took minutes; on one thread it takes a fifth of a second.
- **Copy text copies before its veils close.** On Wayland only a client with the keyboard may set the clipboard, so
  the veils stay up while the text is read. Their drag is theirs alone: `os::pause_gestures` keeps the mouse hook from
  hearing it as a jiggle.
- **GNOME gives the screen only through a portal.** `os::screen::read_all` asks it when the compositor offers no
  copy, or KWin refuses one (an unpackaged breve before Plasma 6.8). It may wait for the user, so it is never called on the UI thread, which is why Magnify, which reads there,
  still can't use it. The portal's picture is deleted once read.
- **Cleaner never deletes.** It moves to the Recycle Bin or the FreeDesktop Trash. `model::cleaner::removable`
  refuses short or relative paths, so a bad root can't send a whole drive there. `FOF_NOCONFIRMATION` alone
  deletes for good what is too big for the Recycle Bin; `FOF_WANTNUKEWARNING` makes the shell ask first.
- **Cleaner measures from the folder listing.** On Windows `DirEntry::metadata` comes with the listing, while
  `fs::symlink_metadata` opens and closes every file, which is slow in caches of hundreds of thousands. Places
  are measured in parallel with rayon, and the card reads a shared tally to show the count and to stop the walk.

## Kits that take the open notch

A kit can put a stage over the Kits page (`Kit::stage`): the open notch takes the stage's size and shows it
instead of the tiles, and the Kits button puts it away. Camera is the first. Its capture thread (Media
Foundation's source reader on Windows, V4L2 through `linuxvideo` on Linux) runs only while the picture shows:
the kit drops its end of the channel when a frame arrives with the Kits page off screen, and the thread ends at
its next frame, so folding the notch or turning the page lets the camera go without a hook in either. Each frame
is a new `RenderImage`, the last one taken off the GPU as it is replaced.

Remove background is the second: its worker cuts each picture at full size once and draws the stage's four
previews (one per backdrop) right after, so changing the backdrop swaps a picture instead of compositing on the
UI thread. Copy and Save put the full-size result together again on a thread of their own.

## Adding a kit

1. **Rules** in `crates/model`, with their tests, as for any feature.
2. **A type** in `src/kits/` implementing `Kit` and `Default`, and `Card` if it shows on the Kits page. Its
   listeners and tasks go through `update_kit`; its redraws are booked as in [Features](features.md).
3. **A line in `CATALOG`**: its id, its name, whether a new lineup has it on, and its `about` for the Store
   (ledge, icon, a line on what it does, and what it reaches beyond breve for), and `options` if it has any. Its
   row in the Store, its gear and pane, its tile, the drag that orders it and `BREVE_NO_KITS` come with it.
4. **Docs**: a section in `docs/user/`, as for any feature.
