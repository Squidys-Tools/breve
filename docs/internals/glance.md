# Glance

Decisions behind [Glance](../user/glance.md). Nothing polls but a growing download's size.

- **Downloads** are told apart from the Downloads folder's changes alone (`ReadDirectoryChangesW` on Windows,
  inotify on Linux, each on a thread that blocks in it): browsers write to a partial file (`.crdownload` for
  Chrome and Edge, `.part` for Firefox) and rename it when it's done, or delete it if cancelled. Nothing says how
  big a download will be, so there's no ring filling up, only the size so far, every 250 ms while it grows.
  Windows reports a file's new size only when a handle on it closes, and the browser keeps its own open, so a
  thread of the glance's own sizes the running downloads every 250 ms, on both systems alike; it sleeps while
  none runs. A paused or failed download keeps its partial file, so it never visibly ends; it goes a minute after
  it last grew, and from then on nothing sizes it until the folder reports a change to it.
- **Bluetooth audio** comes from `IMMNotificationClient`: an output endpoint turning active or going away. Its
  device container is looked up in Configuration Manager to tell Bluetooth from a monitor's speakers, and for
  the name and battery; a device's several endpoints count once. While it stays connected, a `DeviceWatcher` on
  its container, asking for the battery property, wakes the thread whenever a node's battery changes, including
  the late first reading Windows often gets a few seconds after the connection. A change while the glance
  shows updates it in place (its 3 s start again); after that, only falling below 20% or 10% brings it back.
- **A headset's model** comes from the product ids in its profile nodes' instance ids, read with the rest from
  Configuration Manager, and is looked up in `devices/catalog.toml`, compiled in; the name is only a fallback,
  since users rename their devices. Connecting opens with a card that has the notch to itself for 3 s, then
  shrinks to the row for its 3 s; a low battery brings back only the row. The card plays its picture's turntable
  once (1.4 s) and then holds the first view, so nothing repaints after. The spin redraws on each of the display's
  frames: a timer would wait two of Windows' 15.6 ms ticks. It has a frame for each of a 60 Hz display's, drawn on
  the CPU in the spin's order, a dozen at a time, on all but two cores so the UI thread and the compositor keep
  theirs. The spin starts once the first dozen are in (about 0.1 s) and the rest stay ahead of it. The frames are
  released, GPU textures too, when the card goes, so an idle breve holds none. See
  [Headsets and the device catalog](../operations/devices.md).
- **AirPods and Beats** report each bud and the case only in Apple's Bluetooth LE broadcasts (manufacturer
  data, proximity pairing); Windows gives one battery at most. A passive scan listens for 8 s as an Apple
  headset connects and whenever Windows' battery for it moves, then stops: it is radio time, so it never runs
  on its own. Strangers' AirPods broadcast too, so a scan takes only its model's, at -70 dBm or nearer, and
  keeps the nearest. Once the buds have spoken, Windows' single number only starts another scan.
- **What runs on tucks away**: a download, a zip or a countdown shows for 10 s (`GLIMPSE`), then leaves the
  peek, so the notch folds as if nothing lasted. A countdown comes back for its last 20 s (`FINALE`); one with no
  known end comes back for 20 s as it ends, as what followed it (a finished download, a failed zip) or as
  `Glance::Ended`. Each turn is one booked timer, like any expiry, and a tucked countdown doesn't tick, so
  nothing redraws while it is out of sight. A countdown that changes (started, resumed, its next phase) is new
  and shows again. A tucked zip can't be clicked to cancel; open on hover or a click opens the notch as usual.
- **The notch rests in the peek** while a glance shows: the folds that went to the island's rest go to
  `resting()` instead, and a drag up to the edge opens the notch from that peek as it does from hidden.
