<p align="center">
  <img src="./assets/app-icon/dark.png" width="80" height="80" alt="Breve logo" />
</p>

<h1 align="center">Breve</h1>

<p align="center">A glass notch at the top of the screen that holds your files,<br/>shows what is playing and keeps your clipboard.</p>

<p align="center">
  <a href="https://github.com/Squidys-Tools/breve/releases"><strong>Download</strong></a> ·
  <a href="./docs/README.md">Docs</a>
</p>

<p align="center">
  <img src="./assets/readme/hero.png" width="100%" alt="The open notch holding files over the desktop" />
</p>

Breve (formerly topsy) is a free, open-source take on [Droppy](https://getdroppy.app) for Windows and Linux,
written in native Rust on [GPUI](https://crates.io/crates/gpui). Real acrylic glass, no webview, no background polling. An
always-on app that idles at close to 0% CPU.

## What you get

- **[A notch that stays out of the way.](./docs/user/notch.md)** Hidden until you rest the cursor on the top edge, and never takes focus.
- **[A ledge for files.](./docs/user/ledge.md)** Drop files on the notch, drag them out to any window later.
- **[A stash that comes to you.](./docs/user/stash.md)** Jiggle a drag anywhere and a floating tray flies in to catch it.
- **[Now Playing.](./docs/user/now-playing.md)** Art, controls and level bars in the notch or a floating glass player.
- **[Clipboard history.](./docs/user/clipboard-history.md)** Ctrl+Alt+V: text, links, colours, images, files. Search, pin, paste.
- **[A launcher.](./docs/user/launcher.md)** Alt+Space opens apps and files, with typo-proof instant search over millions of them.
- **[Snippets.](./docs/user/snippets.md)** Keywords expand into text you type often, anywhere. Takes Raycast's export.
- **[Transform.](./docs/user/transform.md)** Compress, convert, resize, trim, make GIFs and PDFs, cut out backgrounds. Nothing uploaded.
- **[LocalSend.](./docs/user/localsend.md)** Send files to a phone or computer nearby, straight from the ledge or stash.
- **[Kits.](./docs/user/kits.md)** Optional extras from the Kit Store: calendar, Focus timer, weather, lyrics, per-app volume.
- **[HUDs and glances.](./docs/user/huds.md)** Volume, brightness and battery in the notch instead of Windows' flyouts.

<p align="center">
  <img src="./assets/readme/player.png" width="32%" alt="The floating player in liquid glass" />
  <img src="./assets/readme/stash.png" width="32%" alt="The stash, a floating file tray" />
  <img src="./assets/readme/transform.png" width="32%" alt="The Transform panel" /><br/>
  <img src="./assets/readme/clipboard.png" width="72%" alt="Clipboard history with a link preview" />
</p>

## Install

Breve has no stable release yet. A nightly build of `main` comes out every 8 hours when something has changed.

### Windows

Download `breve-setup.exe` from the newest [Nightly](https://github.com/Squidys-Tools/breve/releases) and run
it: nothing to answer, no admin rights. Breve is not code-signed, so Windows SmartScreen warns the first time:
choose **More info**, then **Run anyway**. Uninstall from *Installed apps* whenever you like. Or with [Scoop](https://scoop.sh):

```powershell
scoop install https://github.com/Squidys-Tools/breve/releases/download/scoop/breve.json
```

### Linux

The Linux build is new: it has only been tested on simulated desktops, so expect rough edges and please report
them. It works best on compositors with `wlr-layer-shell`, such as Sway, Hyprland and KDE (before Plasma 6.8, install
a package there: KDE keeps other windows and the screen from anything else); GNOME runs it through XWayland,
without glass. Download the file for your system from the newest
[Nightly](https://github.com/Squidys-Tools/breve/releases):

| System | File | Install |
|---|---|---|
| Ubuntu 24.04, Debian 13 or newer | `breve-linux-x86_64.deb` | `sudo apt install ./breve-linux-x86_64.deb` |
| Fedora | `breve-linux-x86_64.rpm` | `sudo dnf install ./breve-linux-x86_64.rpm` |
| openSUSE Tumbleweed | `breve-linux-x86_64.rpm` | `sudo zypper install --allow-unsigned-rpm ./breve-linux-x86_64.rpm` |
| Arch | None | Use [Breve's pacman repository](#arch-linux) |
| Anything else | `breve-linux-x86_64.AppImage` | `chmod +x breve-linux-x86_64.AppImage`, then run it |

Breve needs glibc 2.39 or newer and a Vulkan driver. [Known gaps](./docs/internals/known-gaps.md) lists what
the Windows version has that Linux doesn't yet.

#### Arch Linux

Add Breve's pacman repository to the end of `/etc/pacman.conf` once:

```sh
sudo tee -a /etc/pacman.conf <<'EOF'

[breve]
SigLevel = Optional TrustAll
Server = https://github.com/Squidys-Tools/breve/releases/download/pacman
EOF
```

Then `sudo pacman -Syu breve` installs it and updates it with the rest of your system. `TrustAll` is needed
because Breve's packages aren't signed yet.

### Updates

Breve keeps itself up to date: when a newer nightly is downloaded, the notch says so and *Restart to update*
installs it ([Updates](./docs/user/settings.md#updates)). Turn on *Start with Windows* (or *Start at login*)
to keep it running.

## Build from source

Breve builds with the GNU Rust toolchain (pinned in `rust-toolchain.toml`), a MinGW-w64 `gcc` on `PATH`, and
`fxc.exe` from the Windows SDK (or `scripts/get-fxc.ps1`, no admin needed). No MSVC.

```powershell
cargo run --release
```

On Linux, it's the stable toolchain and a few system libraries. [Building](./docs/operations/building.md) has the
details for both, and [CI](./docs/operations/ci.md) explains how to build the artifact for any branch.

## Documentation

- [Using Breve](./docs/README.md#using-breve): a page per feature.
- [Working on Breve](./docs/README.md#working-on-breve): building, test switches, live checks, and the
  decisions and traps behind the design. Start with [AGENTS.md](./AGENTS.md).

## License

[MIT](LICENSE). The crates this builds on are all permissively licensed; a distributed binary should ship
their notices. The tools Transform downloads on first use (FFmpeg under the GPL, ImageMagick, oxipng, pdfium)
are fetched from their own releases, never bundled. The icons in `assets/icons/` are from
[Lunicons](https://lunicons.app) and are not covered by this project's license (`assets/icons/LICENSE.md`):
you may use them as part of this project and its forks; to use them anywhere else, get a license at
https://lunicons.app/license.
