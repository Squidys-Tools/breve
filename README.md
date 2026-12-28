# Breve

A free, open-source take on [Droppy](https://getdroppy.app) for Windows, and now Linux: a glass notch at the top of the screen
that holds your files, shows what is playing and keeps your clipboard. Native Rust on
[GPUI](https://crates.io/crates/gpui), with real acrylic glass, no webview and no background polling. It was
first called topsy: an install of that moves itself, its settings and its state over on the first launch of
this one.

![The open notch holding four files](assets/screenshot.png)

## What it does

- **[A notch that stays out of the way.](./docs/user/notch.md)** Hidden until you rest the cursor on the top
  edge of the screen. It never takes the focus from the app you are in.
- **[A ledge for files.](./docs/user/ledge.md)** Drop files on the notch, then drag them out to any window
  later, as you would from Explorer.
- **[A stash that comes to you.](./docs/user/stash.md)** Jiggle a drag anywhere on screen and a floating file
  tray flies in under the pointer to catch it. Rename, share or hand over everything at once.
- **[LocalSend.](./docs/user/localsend.md)** Send files from the ledge or the stash straight to a phone or another
  computer nearby that has [LocalSend](https://localsend.org), and receive theirs on the ledge.
- **[Now Playing.](./docs/user/now-playing.md)** The art, title, progress and controls of whatever Windows is
  playing, with level bars that move with the music. Pull it out of the notch into a floating player that stays
  on screen, in liquid glass.
- **[Clipboard history.](./docs/user/clipboard-history.md)** Ctrl+Alt+V opens everything you copied: text,
  links, colours, code, images and files. Search, pin, paste.
- **[A launcher.](./docs/user/launcher.md)** Alt+Space opens apps, commands and files. File search answers before the
  next keystroke over millions of files, forgives typos and shows what is in each file.
- **[Snippets.](./docs/user/snippets.md)** Text you type often, swapped in wherever you type its keyword, with dates,
  the clipboard and blanks to fill in. Takes Raycast's export.
- **[HUDs.](./docs/user/huds.md)** Volume, brightness and battery changes drop the notch down instead of
  Windows' flyouts. Click the volume to play from other speakers or headphones.
- **[Glance.](./docs/user/glance.md)** A running download or Bluetooth headphones coming and
  going hold the notch down while they last.
- **[Kits.](./docs/user/kits.md)** Small features you switch on one by one in the Kit Store: a
  calendar, a Focus mode timer, system stats, the weather, lyrics beside the player and more, shown as kits and
  in the peek, the tray icon's menu and a file's right-click menu.
- **[Transform.](./docs/user/transform.md)** Compress, convert, resize, trim, turn into a GIF or a PDF, strip
  metadata or cut out the background, all on your PC.
- **[Quick convert.](./docs/user/quick-convert.md)** Select files in Explorer, press Alt+F (on Linux,
  right-click them), and pick what they become from a ring at the pointer.
- **[Arrange windows.](./docs/user/arrange.md)** Hold Caps Lock and flick the window in front into a half, a third
  or a corner of the screen.
- **[Tray icon and settings.](./docs/user/settings.md)** Start with Windows, a *Send to* entry in Explorer
  or your Linux file manager, and a black notch if you prefer it to glass.

## Install

Breve has no stable release yet. A nightly build of `main` comes out every 8 hours when something has changed:

1. Download `breve-setup.exe` from the newest **Nightly** on the
   [releases page](https://github.com/Squidys-Tools/breve/releases).
2. Run it. It installs Breve in `%LOCALAPPDATA%\Programs\breve` and starts it, with nothing to answer and no
   admin rights. Running it again reinstalls over the Breve already there.
3. Breve is not code-signed, so Windows SmartScreen warns the first time: choose **More info**, then **Run
   anyway**.

Or install it with [Scoop](https://scoop.sh):

```powershell
scoop install https://github.com/Squidys-Tools/breve/releases/download/scoop/breve.json
```

Breve adds itself to Start and to *Installed apps*, where *Uninstall* removes it (with Scoop, use
`scoop uninstall breve` instead). Turn on *Start with Windows*
from the tray icon's menu to keep it running. Breve keeps itself up to date: when a
newer nightly is downloaded, the notch says so and *Restart to update* installs it
([Updates](./docs/user/settings.md#updates)). The settings window shows which build you run.
[CI, the artifact and nightlies](./docs/operations/ci.md) explains how to build one for any branch.

### Linux

The Linux build is new: it has only been tested on simulated desktops, so expect rough edges and please report
them. It works best on compositors with `wlr-layer-shell`, such as Sway, Hyprland and KDE (before Plasma 6.8, install
a package there: KDE keeps other windows and the screen from anything else); GNOME runs it through XWayland, without
glass.

1. Download the file for your system from the newest **Nightly** on the
   [releases page](https://github.com/Squidys-Tools/breve/releases), and install it from the folder it is in:

   | System | File | Install |
   |---|---|---|
   | Ubuntu 24.04, Debian 13 or newer | `breve-linux-x86_64.deb` | `sudo apt install ./breve-linux-x86_64.deb` |
   | Fedora | `breve-linux-x86_64.rpm` | `sudo dnf install ./breve-linux-x86_64.rpm` |
   | openSUSE Tumbleweed | `breve-linux-x86_64.rpm` | `sudo zypper install --allow-unsigned-rpm ./breve-linux-x86_64.rpm` |
   | Arch | None | Use [Breve's pacman repository](#arch-linux) |
   | Anything else | `breve-linux-x86_64.AppImage` | `chmod +x breve-linux-x86_64.AppImage`, then run it |

2. Start Breve from your apps. It needs a Vulkan driver.
3. Turn on *Start at login* in its settings to keep it running.

Breve updates itself, as on Windows; an installed package asks for your password first
([Updates](./docs/user/settings.md#updates)). Breve needs glibc 2.39 or newer,
so older distributions can't run it, the AppImage included.
[Known gaps](./docs/internals/known-gaps.md) lists what the Windows version has that Linux doesn't yet.

#### Arch Linux

Breve has a pacman repository of its own. Add it to the end of `/etc/pacman.conf` once:

```sh
sudo tee -a /etc/pacman.conf <<'EOF'

[breve]
SigLevel = Optional TrustAll
Server = https://github.com/Squidys-Tools/breve/releases/download/pacman
EOF
```

Then install it as any package. `sudo pacman -Syu` updates it with the rest of your system:

```sh
sudo pacman -Syu breve
```

`TrustAll` is needed because Breve's packages aren't signed yet.

## Build from source

Breve builds with the GNU Rust toolchain (pinned in `rust-toolchain.toml`), a MinGW-w64 `gcc` on `PATH`, and
`fxc.exe` from the Windows SDK (or `scripts/get-fxc.ps1`, no admin needed). No MSVC.

```powershell
cargo run --release
```

On Linux, it's the stable toolchain and a few system libraries. [Building](./docs/operations/building.md) has the
details for both.

## Documentation

- [Using Breve](./docs/README.md#using-breve): a page per feature.
- [Working on Breve](./docs/README.md#working-on-breve): building, test switches, live checks, and the
  decisions and traps behind the design. Start with [AGENTS.md](./AGENTS.md).

## License

[MIT](LICENSE). The crates this builds on (GPUI and its dependency tree, 485 packages on Windows) are all
permissively licensed (MIT, Apache-2.0, BSD, Zlib, ISC and similar); a distributed binary should ship their
notices. The tools Transform downloads on first use (FFmpeg under the GPL, ImageMagick, oxipng, pdfium) are
separate programs fetched from their own releases, never shipped with Breve. The icons in `assets/icons/` are
from [Lunicons](https://lunicons.app) and are not covered by this project's license (`assets/icons/LICENSE.md`):
you may use them as part of this project and its forks; to use them anywhere else, get a license at
https://lunicons.app/license. The media controls (play, pause, skip, stop) and the Store's gears are the solid
style, the rest outline.
