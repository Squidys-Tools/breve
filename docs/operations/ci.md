# CI, the artifact and nightlies

CI (`.github/workflows/build.yml`) runs on a GitHub Windows runner, which has the Windows SDK and a MinGW gcc. It
runs the same gates as `scripts/check.ps1` (`scripts/check-structure.ps1`, `cargo fmt --check`, clippy with
`-D warnings` on all targets, the full `cargo test`, each across the workspace), in release, then builds the exe.
A second job, `linux`, runs clippy and the tests across the workspace on Ubuntu, so the Linux port can't
regress. It installs software Vulkan
(`mesa-vulkan-drivers`) so the controls' glass is drawn for real (`BREVE_LIVE_TESTS=1` makes a missing GPU a failure),
and libxcb, which x11rb links once GPUI turns on its XCB support. The lens has tests of its own in breve's GPUI fork,
which runs them on every push there.
When it fails, read its log (`gh run view <id> --log-failed`) and fix the cause. `main` is kept green, so a
failure on a branch is that branch's.

## The `breve-windows-gnu` artifact

CI builds the release exe, then `breve-setup.exe` carrying it, and uploads both as the `breve-windows-gnu` artifact for every push to `main` and for a
run started by hand, not for pull requests:

```powershell
gh workflow run build.yml --ref <branch>
```

or **Run workflow** on the repository's **Actions** tab. Download the artifact from that run: no Rust, MinGW or
SDK is needed to run it. A cold build takes about 20 minutes.

The `linux` job uploads the release binary the same way, as `breve-linux-x86_64`. It runs on a Wayland
compositor with `wlr-layer-shell` (see [Building](building.md)); unzip it and `chmod +x breve`, since the
artifact zip drops the mode. The packages made of it are in `breve-linux-packages`.

The developer often tests from a machine without admin rights using this artifact, so CI is part of the product:
keep it green and keep the artifact working.

## Nightlies

`.github/workflows/nightly.yml` publishes `main` as a GitHub prerelease every 8 hours, from midnight US Eastern
standard time (05:08, 13:08 and 21:08 UTC; cron has no time zone, so it is an hour later in local time during
daylight saving). A scheduled run publishes only when `main` has moved since the last nightly; a run by hand
(`gh workflow run nightly.yml`) always publishes. Setting the repository variable `PAUSE_NIGHTLY` to `true`
stops the scheduled runs.

It calls `build.yml`, so a nightly passes the same gates as every PR. The tag is
`v<next patch>-nightly.<UTC date>.<run number>`, as T3 Code's nightlies are. The release carries
`breve-setup.exe`, which people download; `breve-portable.exe`, the bare app, which a nightly downloads and puts in
place of its own `breve.exe` (so *Start with Windows* keeps pointing at it); `breve-linux-x86_64`, the bare app on Linux,
which updates itself the same way; the Linux packages, which an installed one downloads its own format of; and their `SHA256SUMS` with
its signature. A nightly is never marked latest, so a stable release later takes `releases/latest` without a change here.

### The update key

Breve installs only a nightly whose `SHA256SUMS.sig` matches `packaging/update-key.pem`, so a changed release file is
refused. The private half is the secret `UPDATE_KEY` in the `release` environment, which only `main` can use, and
in the publisher's own backup. The signature covers the version too, so an old release can't be passed off as a
newer one. `scripts/sign-release.sh` checks it against the committed public key and stops the nightly before it is
published if they don't match.

To make the key, on your own computer (Git for Windows has `openssl` in Git Bash):

```sh
openssl genpkey -algorithm ed25519 -out breve-update-key.pem
openssl pkey -in breve-update-key.pem -pubout
```

1. In the repository's *Settings > Environments*, make `release`, and under *Deployment branches and tags* allow
   only `main`.
2. Add the environment secret `UPDATE_KEY` with all of `breve-update-key.pem`, its `BEGIN` and `END` lines
   included.
3. Commit what the second command printed as `packaging/update-key.pem`.
4. Move `breve-update-key.pem` to a password manager. GitHub never shows a secret again.

Every installed Breve trusts only the key it was built with. If the key is lost or replaced, everyone has to install
the next nightly by hand, so replace it only if it leaks.

`scripts/package-linux.sh` makes the packages. [nfpm](https://nfpm.goreleaser.com) writes the `.deb`, `.rpm` and Arch
package from `packaging/linux/nfpm.yaml`, and the AppImage is AppImage's own runtime, a pinned release, with a
squashfs image after it. They are unsigned, and there is no apt or dnf repository, so only pacman
finds a newer one by itself. Its repository is the release tagged `pacman`, which each nightly's `pacman` job gives the new
package and database: pacman reads both from one fixed address, and takes no package from another release's. A new library in `ldd breve`, or one loaded by name, has to be added to all three
lists of dependencies in `nfpm.yaml`.

Scoop installs from `breve.json` on the release tagged `scoop`, which each nightly's `scoop` job makes from
`packaging/windows/scoop.json`. It is not a bucket in this repository: that needs a commit to `main` for every nightly,
which would itself be a reason to publish the next one.

A nightly's build uses the `dist` profile instead of release: whole-program LTO and no symbols make it about half
the download, for about 7 more minutes of build. The build stamps `BREVE_RELEASE_VERSION` into the exe, which the settings page's About shows in place of the crate
version. It is a build-time variable, not a `BREVE_*` run switch.

The exe is unsigned, so SmartScreen warns on first run. Signing needs a paid certificate; until then the release
notes tell people how to get past the warning.
