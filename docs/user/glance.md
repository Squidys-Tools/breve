# Glance

While something is going on, the notch stays down a little wider and shows it, after Droppy's:

- **A browser download**, with its name and the size it has reached, then a green tick and *Done*. It runs for
  as long as the download grows, or a minute after it stops growing (paused or failed), and goes 3 s after it
  finishes. Clicking a finished download shows it in Explorer.
- **Bluetooth headphones or a speaker** connecting: a card with its shape, its name and its battery where
  Windows knows it (AirPods and Beats show each bud and the case), which shrinks to a row after 3 s. Leaving shows for 3 s too, and a connected one comes back
  when its battery drops below 20% and 10%.
- **A zip or an extraction** from the ledge or the stash that takes more than a moment, with how far it is.
  Clicking it cancels it. A failed one says so for 6 s.
- **A [Focus mode](kits.md) session ending**, with what comes next, for 3 s.
- **A running Focus mode or Stay Awake**, counting down, for as long as it runs.

What runs on (a download, a zip or an extraction, Focus mode, Stay Awake) shows for 10 s, then tucks away and
lets the notch fold. One with an end it counts down to comes back for its last 20 s. One with no known end comes
back for 20 s when it ends: a download's *Done* (or *Stopped*), a zip's *Done*, Stay Awake's *Off*.

Two show side by side, newest first. Clicking anything else opens the notch as usual, and an
open notch folds back to the glance. A HUD takes over the notch for its moment, and a fullscreen app in front
keeps it hidden. The *Glance* setting turns it all off (see [Tray icon and settings](settings.md)).

## Good to know

- Only the Downloads folder is watched, so a download saved elsewhere doesn't show. There is no progress ring,
  because nothing says how big a download will be.
- A download already running when Breve starts shows once it next grows.

## Your headset

Breve knows popular headsets by model and draws each as its shape: earbuds with or without stems, headphones
or a speaker. One it doesn't know gets the shape its name suggests. To have yours recognised, connect it and
choose *Add My Headset* in the [launcher](launcher.md): if you have Claude Code, Codex or Antigravity installed, it
opens one to add your headset to Breve and send the change for you, asking before anything leaves your
machine. Otherwise it opens a new GitHub issue in your browser with the names and ids of your Bluetooth audio
devices filled in, which GitHub sees as the page opens; nothing is posted until you check and send it.
