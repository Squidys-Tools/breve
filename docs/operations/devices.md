# Headsets and the device catalog

breve recognises a headset by model through [`devices/catalog.toml`](../../devices/catalog.toml): each entry
gives a model its name, its shape and the rules that match it. A device no entry matches still shows, drawn as
the shape its name and Bluetooth class suggest. The rules are in `crates/model/src/headset/`.

## Adding a headset

The usual way is breve's own: *Add My Headset* in the launcher, `breve.exe --do add-headset` or `breve.exe
--add-headset`. It writes `%LOCALAPPDATA%\breve\add-headset\context.json` (the user's Bluetooth audio devices:
names, product ids, class, battery and device ids, with Bluetooth addresses blanked) beside
[`PLAYBOOK.md`](../../.github/devices/PLAYBOOK.md), then opens a console running the first of `claude`,
`codex` or `agy` on `PATH`, told to follow the playbook. Without one, it opens a prefilled
[*Add a headset*](../../.github/ISSUE_TEMPLATE/add-headset.yml) issue instead. The playbook is compiled into
breve and tells the agent to prefer the copy on `main`, so improving it helps old installs too.

By hand, with a `context.json` from that menu:

```
cargo devices match <context.json>     which entry each device matches, and why
cargo devices add <context.json> --device "<name>" --slug <slug> [--name "<model>"] [--form <form>]
cargo devices check                     the catalog's checks, as the tests run them
```

`add` puts the device's product ids on the entry with that slug, or makes a new entry, which needs `--name`.
`cargo devices` is its own crate (`crates/devices`), depending only on `crates/model`, so it builds in seconds
without GPUI.

Then preview it: `BREVE_FAKE_DEVICE=<slug>:80` (or `:L80,R75,C40` for earbuds that report each bud) shows the
entry connecting at startup, card and all, on a build with the new catalog ([Running](running.md)).

## What makes a good entry

- **Product ids from a real device.** A classic Bluetooth headset carries its Device ID profile's vendor and
  product ids in its profile nodes' instance ids (`..._VID&0001004C_PID&2014\...`); the first four digits say
  who assigned the vendor id (`0001` Bluetooth SIG, `0002` USB-IF). A name rule is the fallback, for devices
  without ids: the model's part of the name, never the user's ("AirPods Pro", not "Chris's AirPods Pro").
- **One entry per model.** Variants that look the same (a Lightning and a USB-C case) share an entry with both
  ids.
- **The shape the user sees.** `stem-buds`, `buds`, `over-ear` or `speaker`, checked with someone who owns it.

## Pictures

A headset's card plays a turntable: 24 views a full turn apart, starting from a three-quarter view. breve draws
them itself, on the CPU, from the model's `model.glb` (`crates/model/src/headset/render/`), once per shape and
display scale, in a background thread as the card first shows; the spin starts when they are ready. It draws in
the studio Cycles uses (`devices/studio.py`: the camera, the five area lights and a dark world to reflect), so
a model judged in Blender looks the same in the notch, at the card's real size on any display.

What the glTF carries is all breve draws: the final meshes, each material's Principled BSDF base colour,
metallic and roughness *values*, and ambient occlusion `devices/export.py` bakes into the vertex colours.
Procedural detail plugged into a material shows in Cycles only, so a part's look has to hold with its plain
values; set them to its average look. The export brings the model under 24,000 triangles.

- **The generic shapes** are code: `devices/generic/over_ear.py`, `stem_buds.py`, `buds.py` and `speaker.py`,
  each a `build()`. The headphones and the speaker are modelled at real size with the helpers in `shapes.py`
  (lofted shells, swept parts). Both earbud shapes show their charging case, imported from a CC BY model kept
  as published in the shape's folder (`source.glb`, credited in its `LICENSE`), with logos and printing left
  out and the finish set in code. Their `model.glb` is compiled into breve, so every headset has a picture.
  `cargo devices generic` exports all four, or one.
- **A model of its own** goes in `devices/<slug>/model.blend`; `cargo devices render devices/<slug>` exports
  it. It must be the contributor's own work or CC0/CC-BY, with a `LICENSE` beside it; never a maker's
  marketing render or CAD file. breve doesn't download per-model pictures yet, so for now every headset shows
  its shape's.
- **What ships, without Blender:** `cargo devices preview <model.glb> <out.png> [size]` draws the turn as breve
  does, all 24 frames in one sheet.

`cargo devices render` and `generic` need [Blender](https://www.blender.org) (`BLENDER=<path to blender.exe>`,
or it is found on `PATH` or in its installer's folder). Blender is a contributor's tool: breve never runs,
downloads or ships it, only the models it exported.

### Modelling loop

Models are judged, not guessed. With [MCP for Blender](https://github.com/ahujasid/mcp-for-blender) connected
to a coding agent, the agent runs a shape's `build()` and `studio.setup()` in the open Blender, looks at it
from several sides in clay, compares it with reference photos of real products (kept out of the repo), fixes
it, and repeats, then exports it and checks `cargo devices preview` at the card's 176 px on black (352 px at
200%). Without the MCP, `devices/render.py` renders it in the studio in Cycles from the command line. Before a
shape is done, check:

- **No holes.** `shapes.open_edges()` lists every part with an open edge; a visible one is a hollow end.
- **Parts that touch, touch.** Measure the gap between parts that meet on the final, smoothed surfaces, and
  look at every joint up close, not only from the four standard views.
- **It reads on black.** An all-black product disappears on the black notch; pick its lighter colourway.
