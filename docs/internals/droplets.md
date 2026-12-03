# Droplets

Droppy's droplets are features you switch on and off one by one. topsy's are the same idea, smaller:
a droplet is a type implementing `Droplet` (`src/droplets/mod.rs`) and one line in its `CATALOG`. The shelf
widgets are the first droplets; their own decisions are in [Shelf widgets](widgets.md).

- **Compiled in, not loaded.** Droppy loads signed Swift bundles into its process. Rust has no stable ABI and
  a GPUI element can't cross a DLL boundary, and a WebAssembly runtime is the kind of always-on weight topsy
  leaves out. So every droplet is built into the exe, and adding one is a pull request. A loader for other
  people's droplets is a layer on top of this, if it is ever wanted; nothing here assumes one.
- **The island owns them, it doesn't host views.** A droplet is plain state in `island.droplets`, never a GPUI
  entity of its own, for the reasons in [Features](features.md). All are made when the island starts, on or
  off, and live as long as it does; what the lineup decides is which ones hear `opened` and show their card.
  Switching one on in the settings calls `switched_on`, and off `switched_off`, which must stop whatever it
  started. A droplet on at launch hears only `launched`, which most ignore: they start their work when the
  Widgets page first shows (`shown`). One that must listen before that (notifications) starts there. Its own
  tasks can still reach it afterwards, so each guards them as it would anyway (the Pomodoro's generation
  counter).
- **Surfaces are optional methods.** The trait's methods all have defaults; a droplet answers only the moments
  and surfaces it uses: a tile on the Widgets page (`card`), options in a pane of the Store (`OPTIONS` in its
  catalog line, read back through `configure`), lines in the tray icon's menu (`menu`), a line in the peek
  (`peek`), a countdown among the Live Activities (`live`), lines in a file's right-click menu
  (`shelf_actions`), and a badge after the Home player's title with a pane it opens beside the player (`badge`,
  `pane`). `step` advances a droplet's own motion each frame, as the island's springs are. The island's code for each surface asks every droplet that is on, in lineup order, so a
  droplet switched off leaves every surface without being told to. A new kind is a new method with a default of
  nothing, added with the first droplet that needs it.
- **Live Activities are pulled.** A droplet says what is running now (`live`); after every `update_droplets`
  the island reconciles the countdowns with that answer. Pausing, ending or switching a droplet off removes its
  countdown with no effect of its own, and a countdown can't be left behind.
- **Options are rules plus one registry value.** What an option can be is `model::droplet_options`; the values are
  saved under `HKCU\Software\topsy\Droplets`, one string per droplet id, holding only what differs from the
  defaults. An option's key and choice labels are saved names, so they follow the id's rule below.
- **One way in, effects back.** A droplet's listeners and tasks reach it with `update_droplet::<D>`, which finds
  it by type, says whether the Widgets page is on screen, and applies the `Effect` it returns. `Effect` is the whole of
  what a droplet may ask of the rest of topsy, so a new ask is a new variant and a compile error until the
  island handles it.
- **The id is the saved name.** The lineup is saved as the droplets' ids (`model::droplets::Lineup`), in the
  registry value the widgets row always used, so a saved row reads the same. An id is never renamed once it
  ships; a saved id this topsy doesn't know is dropped.

## Adding a droplet

1. **Rules** in `crates/model`, with their tests, as for any feature.
2. **A type** in `src/droplets/` implementing `Droplet` and `Default`, and `Card` if it shows on the Widgets page. Its
   listeners and tasks go through `update_droplet`; its redraws are booked as in [Features](features.md).
3. **A line in `CATALOG`**: its id, its name, whether a new lineup has it on, and its `about` for the Store
   (shelf, icon, a line on what it does, and what it reaches beyond topsy for), and `options` if it has any. Its
   row in the Store, its gear and pane, its tile, the drag that orders it and `TOPSY_NO_WIDGETS` come with it.
4. **Docs**: a section in `docs/user/`, as for any feature.
