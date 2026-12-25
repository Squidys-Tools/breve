# Running with test switches

Every `BREVE_*` switch is a field in `src/config.rs`, read once at startup. A new switch is a field there and a
row here.

| Switch | What it does |
|---|---|
| `BREVE_DEMO=1` | Expand and collapse the island by itself. |
| `BREVE_SLOW_MOTION=<n>` | Run the island's, the window switcher's and the arranging ring's springs `n` times slower, to record or judge its motion frame by frame. |
| `BREVE_LOG=1` | Event trace on stderr. |
| `BREVE_EXIT_AFTER_MS=<n>` | Quit after `n` ms. |
| `BREVE_NO_HOOK=1` | Don't install the mouse hook. The notch then rests peeking, as nothing could reveal it. |
| `BREVE_NO_TRAY=1` | No tray icon and no menu, so right-clicking the notch quits. Start with Windows is left alone. |
| `BREVE_NO_MEDIA=1` | Don't watch the system's media session: no Now Playing and no floating player. |
| `BREVE_PLAYER=mini\|player\|expanded` | Open the floating player at launch at this size, in the middle of the screen. Its saved place is neither read nor written. |
| `BREVE_NO_KITS=1` | An empty Kits page that can't be edited, whatever the settings say. |
| `BREVE_NO_KEYS=1` | Leave the volume keys to Windows, whatever the *Volume HUD* setting says, and don't register the sound switcher's shortcut. |
| `BREVE_NO_QUICK_CONVERT=1` | Never register Quick convert's shortcut, whatever the setting says. |
| `BREVE_X11=1` | Linux: run on X11 through XWayland even where Wayland has `wlr-layer-shell`. |
| `BREVE_NO_LOCK_HUD=1` | No Caps Lock or Num Lock HUD, whatever the *Caps Lock HUD* setting says. With `BREVE_NO_KEYS` too, the HUDs install no keyboard hook. |
| `BREVE_IDLE=peek\|open` | What the notch rests as, instead of hidden. The live checks use it. |
| `BREVE_SEED=<path;path>` | Start with these files on the ledge. |
| `BREVE_TRANSFORM=<path;path>` | Open the Transform panel on these files at launch. |
| `BREVE_STATE=<path>` | The ledge's save file, `%LOCALAPPDATA%\breve\shelf.txt` by default (the stash's sits beside it). Set empty to not save. A run with it set also leaves the floating player's saved place alone. |
| `BREVE_CLIPBOARD=<dir>` | Where clipboard history is kept, `%LOCALAPPDATA%\breve\clipboard` by default. Set empty for none. A run with `BREVE_STATE` set keeps none unless this says where, so a live check never touches the real history. |
| `BREVE_LAUNCHER=<dir>` | Where the launcher keeps its app list, icons, favorites, aliases, shortcuts and the index of file names, `%LOCALAPPDATA%\breve\launcher` by default. Set empty for none. A run with `BREVE_STATE` set keeps none unless this says where, and then has no file search. Use it rather than another `LOCALAPPDATA`, which hides every desktop app from the Start menu's list. |
| `BREVE_SNIPPETS=<file>` | Where snippets are kept, `%LOCALAPPDATA%\breve\snippets.json` by default. Set empty for none. A run with `BREVE_STATE` set keeps none unless this says where, so a live check never touches the real ones. |
| `BREVE_LENS=off\|snapshot\|live` | The open notch's lens: none, the screen read once as it opens, or following the screen, whatever the *Live glass* setting says. `off` takes the floating player's lens away too. See [Glass](../internals/glass.md). |
| `BREVE_ARRANGE=map` | The arranging ring as a small map of the screen, a look to try, in place of its petals. |
| `BREVE_MAGNIFY=soft` | The magnifier with a soft edge that fades into the screen, to compare, in place of its glass one. |
| `BREVE_FAKE_DEVICE=<slug>[:<power>]` | Show a headset connecting at startup, for screenshots without the device. The slug is a catalog entry's (`airpods-pro-2`) or a shape's (`stem-buds`, `buds`, `over-ear`, `speaker`); the power is `80`, or `L80,R75,C40` for each bud and the case. See [Devices](devices.md). |
| `BREVE_CUTOUT=<path;path>` | Remove these pictures' backgrounds at launch, as their right-click menu does, when the Remove background kit is on. |
| `BREVE_FAKE_CAMERA=<image>` | The Camera kit shows this picture, mirrored, in place of a camera, for screenshots without one. |
| `BREVE_WELCOME=1\|0` | Drop the notch down shortly after launch to say where it is (the first-run hint) on every launch, recording nothing, or never. Unset, only a first launch says it, and never an update's restart or a run with `BREVE_STATE` set. |
| `BREVE_LOCK_PAM=<service>` | Linux. The PAM service `breve --lock` checks the password with, in place of `breve-lock` where `/etc/pam.d` has one and `login` where it doesn't. |
| `BREVE_REPLACES=<pid>` | Wait for that process to exit before starting. An update's restart sets it on the new breve; nothing else needs it. |
| `BREVE_GLASS=host\|acrylic\|tint\|solid\|clear` | Force a fill and ignore the *Black notch* setting; the default is the notch-shaped live blur, and `host` holds it to the system's host backdrop. See [Glass](../internals/glass.md). |

## Driving a running breve

`breve --do <command>` does what a click would in the breve already running the same exe, through the same
handler, without moving the cursor or taking the focus. A debug build waits and sets the exit code; a release
build is a GUI app, so run it with `Start-Process -Wait -PassThru` to read the code: 0 taken, 1 no breve running
that exe, 2 no such command. A script or an agent drives the island with it, and so does
`scripts/e2e-commands.ps1`.

| Command | Same as |
|---|---|
| `open [home\|ledge\|kits\|settings]` | Clicking the notch, then the capsule's page. It folds after 5 s unless the cursor is over it; each `open` starts the 5 s again. |
| `fold` | Escape on the open notch. Nothing if it is not open. |
| `toggle` | Left click on the tray icon. |
| `stash`, `player`, `quit` | *Show stash* (nothing if it is empty), *Show* or *Hide floating player* (it toggles), *Quit Breve* in the tray icon's menu. |
| `check-updates` | *Check for updates* in the tray icon's menu: a nightly looks for a newer one now (nothing in other builds). |
| `update` | *Restart to update* in the tray icon's menu (nothing until an update is ready). |
| `clear-ledge`, `store`, `add-headset` | Clearing the ledge, the settings page's Store, and *Add My Headset* ([Devices](devices.md#adding-a-headset)), as the launcher lists them. |
| `lock` | *Lock screen* in the tray icon's menu (Linux): starts `breve --lock`. |
| `clipboard`, `launcher` | *Clipboard history* and *App launcher* in the tray icon's menu, with the window in front as the one to hand back to. |
| `calculator-history` | *Calculator History* in the launcher: the launcher on the calculator's history page. |
| `snippets`, `new-snippet` | *Search Snippets* and *Create Snippet* in the launcher: the launcher on that page. |
| `import-snippets`, `export-snippets` | The launcher's commands of those names. Each opens a file dialog. |
| `emoji` | Alt+Shift+E: the launcher on its emoji page, when the Emoji picker kit is on (otherwise logged and ignored). |
| `switcher [back]` | Alt+Tab, or Alt+Shift+Tab with `back`: opens the window switcher, or steps it if it is open, when its kit is on. On Linux the keys held as it opens choose on release; on Windows it then waits for Enter, Escape or a click. |
| `magnify`, `spotless`, `camera`, `cutout` | *Magnify the screen*, *Wipe the keyboard*, *Camera* and *Remove background…* in the tray icon's menu, when their kits are on (otherwise logged and ignored). Magnify and Camera toggle; Spotless starts a lock for the chosen minutes; Remove background asks for pictures. |
| `copy-text` | Alt+Shift+T: holds the displays still to drag over text on them, or lets them go if they are held, when the Copy text kit is on (otherwise logged and ignored). |
| `sound` | Alt+Shift+S, tapped once: opens the sound outputs on the one that played last, or steps on if they are open, and picks after a pause. |
| `quick-convert [file...]` | Quick convert's shortcut, or its ring for these files, when it is on (otherwise logged and ignored). On Linux the file managers' menu entries run it. |
| `localsend <file...>` | *Send with LocalSend…* for these files. |
| `blip <file...>` | *Send with Blip…* for these files. |
| `set <setting> on\|off` | The switch on the settings page. Settings: `black`, `frosted`, `live-glass`, `open-on-hover`, `autostart`, `send-to`, `receive`, `clipboard`, `quick-convert`, `snippets`, `volume-hud`, `lock-hud`, `glance`, `updates`, `lock-screen` (Linux). |

Files go on the ledge as Explorer's Send to puts them: `breve <path>...`. A new action a person can take gets a
name here too (`src/command.rs`).

The developer's own breve may be running, and other worktrees run theirs. Stop only a PID you started; never
kill breve by name (AGENTS.md, The ways to hurt yourself).
