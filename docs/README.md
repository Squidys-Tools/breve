# Breve docs

## Using Breve

- [The notch](./user/notch.md): bringing it down, the peek and the open notch
- [The ledge](./user/ledge.md): parking files on the notch
- [The stash](./user/stash.md): jiggle a drag for a floating file tray
- [LocalSend](./user/localsend.md): send files to phones and other computers nearby, and receive theirs
- [Blip](./user/blip.md): hand files to Blip, to send them to any device or person
- [Now Playing](./user/now-playing.md)
- [Clipboard history](./user/clipboard-history.md)
- [HUDs](./user/huds.md): volume, brightness and battery
- [Glance](./user/glance.md): downloads and Bluetooth audio
- [Kits](./user/kits.md): the Kits page and the Kit Store: calendar, Focus mode, stats, weather, audio,
  Stay Awake, lyrics, notifications, AI stats, Checksum, the app launcher, the window switcher and Arrange windows
- [Transform](./user/transform.md): compress, convert, resize, trim
- [Quick convert](./user/quick-convert.md): a shortcut opens a ring of conversions for Explorer's selection
- [App launcher](./user/launcher.md): Alt+Space opens apps, files and Breve's commands, and an emoji search
- [Snippets](./user/snippets.md): saved text that expands when you type its keyword
- [Window switcher](./user/switcher.md): Alt+Tab as a grid of live window pictures
- [Arrange windows](./user/arrange.md): hold Caps Lock and flick a window into a half, a third or a corner
- [Lock screen](./user/lock-screen.md): `breve --lock` on Linux, the clock and the player over a locked session
- [Tray icon and settings](./user/settings.md): the menu, start with Windows, Send to, updates

---

## Working on Breve

Start with [AGENTS.md](../AGENTS.md), then [Building](./operations/building.md).

Internal notes keep architectural decisions, constraints across components, and traps the source alone does
not explain. Most code changes need no internal doc change. Follow the
[documentation rules](../AGENTS.md#documentation) before adding one.

- [GPUI traps](./internals/gpui.md)
- [breve's GPUI](./internals/gpui-fork.md): the fork it builds from, changing and updating it, and what the patches are for
- [Features and the island](./internals/features.md): how a feature is wired in, and adding one
- [Findings: focus and input](./internals/findings.md)
- [Notch](./internals/notch.md)
- [Glass](./internals/glass.md)
- [Drag and drop](./internals/drag-and-drop.md)
- [Ledge, tray icon and settings](./internals/ledge-and-tray-icon.md)
- [Stash](./internals/stash.md)
- [LocalSend](./internals/localsend.md): finding devices and being found, and why it has its own TLS
- [Now Playing](./internals/now-playing.md)
- [Clipboard history](./internals/clipboard-history.md)
- [HUDs](./internals/huds.md)
- [Glance](./internals/glance.md)
- [Linux](./internals/linux.md): Wayland's layer surfaces and what changes from Win32
- [Lock screen](./internals/lock-screen.md): why breve is the locker, and what keeps that safe
- [Kits](./internals/kits.md): the framework small features are built on
- [App launcher](./internals/launcher.md)
- [File search](./internals/file-search.md): the index of names, and keeping it up without watching the disk
- [Snippets](./internals/snippets.md): hearing a keyword and swapping it, on each platform
- [Window switcher](./internals/switcher.md): taking Alt+Tab without the focus, and DWM's thumbnails
- [Arranging windows](./internals/arrange.md): keeping Caps Lock until it is a tap, and measuring what is seen
- [The Kits page](./internals/kit-page.md)
- [Transform](./internals/transform.md)
- [GNU toolchain and build.rs](./internals/toolchain.md)
- [Not done / known gaps](./internals/known-gaps.md)

### Runbooks

- [Building](./operations/building.md)
- [Running with test switches](./operations/running.md)
- [Headsets and the device catalog](./operations/devices.md): adding a headset, `cargo devices`
- [Live-desktop checks](./operations/live-checks.md)
- [CI, the artifact and nightlies](./operations/ci.md)
- [Measurements](./operations/measurements.md)
