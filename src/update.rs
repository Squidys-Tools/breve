//! Updating a nightly build in place: a check at launch, every 4 hours and when the tray icon's
//! menu asks, a quiet download of the newer exe or package, then the install when the user restarts
//! into it (from the settings page's About, which a click on the HUD opens, or the tray icon's
//! menu), or at the next launch if it takes no password. Only a nightly updates: a local or CI
//! build carries no release version. The rules are in `model::update`, and what differs by
//! platform in `os::update`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use gpui::{App, Context, Entity};

use crate::autostart::RegString;
use crate::log::{LogErr, MissingOk};
use crate::os::http::{self, Response};
pub use crate::os::update::way;
use crate::transform::fetch::{self, Pinned};
use crate::{Island, config, exe, hud, log, os};
use model::download::split_url;
use model::update::{self, Asset, Check, Installed, Nightly, Way};

mod signature;

/// What the settings page shows: the release version a nightly is stamped with
/// (`.github/workflows/nightly.yml`), else the crate's.
pub const VERSION: &str = match STAMP {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
pub(crate) const STAMP: Option<&str> = option_env!("BREVE_RELEASE_VERSION");

const RELEASE_PAGE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/tag/v");

const API: &str = "api.github.com";
const RELEASES: &str = "/repos/Squidys-Tools/breve/releases?per_page=20";
/// GitHub's release list, with every asset; a page of 20 is well under this.
const LIST_LIMIT: usize = 4 << 20;
const MAX_REDIRECTS: usize = 4;
const EVERY: Duration = Duration::from_secs(4 * 60 * 60);
const SETTING: RegString<'static> = RegString::new(r"Software\breve", "Updates");

/// The downloaded, checked nightly waiting to be installed.
static READY: Mutex<Option<Nightly>> = Mutex::new(None);
static RESTARTING: AtomicBool = AtomicBool::new(false);
static INSTALLING: AtomicBool = AtomicBool::new(false);
/// Wakes the update thread to check now.
static CHECK_NOW: OnceLock<mpsc::SyncSender<()>> = OnceLock::new();

/// What a check tells the UI thread.
enum Found {
    Ready(Nightly),
    /// Only for a check the user asked for, which has to answer either way.
    Checked(Check),
}

fn running() -> Option<Nightly> {
    STAMP.and_then(Nightly::parse)
}

pub fn is_enabled() -> bool {
    SETTING.value().as_deref() != Some("off")
}

pub fn set_enabled(on: bool) -> crate::os::Result<()> {
    if on {
        SETTING.remove()
    } else {
        SETTING.set("off")
    }
}

pub fn ready() -> Option<Nightly> {
    READY.lock().ok().and_then(|ready| *ready)
}

fn dir() -> io::Result<PathBuf> {
    Ok(fetch::root()?.join(way().folder()))
}

/// The newest downloaded nightly newer than `current`, with its file.
fn downloaded(current: Nightly) -> Option<(Nightly, PathBuf)> {
    fs::read_dir(dir().ok()?)
        .ok()?
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let version = Nightly::from_file_name(path.file_name()?.to_str()?, way())?;
            (version > current).then_some((version, path))
        })
        .max_by_key(|(version, _)| *version)
}

/// At launch, before anything starts: a nightly downloaded earlier and never restarted into is
/// installed now, and started in this one's place with the same arguments. True if it was. One that
/// takes a password waits to be asked for, so logging in never opens with a password prompt.
pub fn install_downloaded() -> bool {
    let Some(current) = running() else {
        return false;
    };
    match way() {
        Way::Swap(_) if is_enabled() => {}
        Way::Swap(_) | Way::Package(_) | Way::Page => return false,
    }
    let Some((version, path)) = downloaded(current) else {
        return false;
    };
    log(&format!("update: installing {version} at launch"));
    swap(&path).log_err().is_some() && relaunch().log_err().is_some()
}

/// Check now, every 4 hours and on [`check_now`], downloading a newer nightly in the background;
/// when one is ready, the island shows the HUD and every surface offers the restart.
pub fn start(cx: &mut App, island: &Entity<Island>) {
    let Some(current) = running() else {
        return;
    };
    if let Ok(exe) = exe::path() {
        fs::remove_file(old(&exe)).missing_ok().log_err();
    }
    let (found, heard) = async_channel::bounded(1);
    let (ask, asked) = mpsc::sync_channel(1);
    if CHECK_NOW.set(ask).is_err() {
        log("update: started twice");
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("update".into())
        .spawn(move || {
            let mut offered = None;
            let mut manual = false;
            loop {
                if manual || is_enabled() {
                    let outcome = match check(current).log_err() {
                        Some(Some(version)) if manual || offered != Some(version) => {
                            offered = Some(version);
                            Some(Found::Ready(version))
                        }
                        Some(Some(_)) => None,
                        Some(None) => manual.then_some(Found::Checked(Check::UpToDate)),
                        None => manual.then_some(Found::Checked(Check::Failed)),
                    };
                    if let Some(outcome) = outcome
                        && found.send_blocking(outcome).is_err()
                    {
                        return;
                    }
                }
                manual = match asked.recv_timeout(EVERY) {
                    Ok(()) => true,
                    Err(RecvTimeoutError::Timeout) => false,
                    Err(RecvTimeoutError::Disconnected) => return,
                };
            }
        });
    spawned.log_err();
    crate::app::forward(cx, island, heard, |island, found, cx| {
        let event = match found {
            Found::Ready(version) => {
                if let Ok(mut ready) = READY.lock() {
                    *ready = Some(version);
                }
                log(&format!("update: {version} ready"));
                hud::Event::Update(version)
            }
            Found::Checked(check) => hud::Event::UpdateCheck(check),
        };
        island.update_hud(cx, |hud, mode, cx| hud.show(event, mode, cx));
    });
    cx.on_app_quit(|_| {
        if RESTARTING.load(Ordering::Relaxed) {
            relaunch().log_err();
        }
        async {}
    })
    .detach();
}

/// Check for a newer nightly now, even with the setting off. False when this build doesn't
/// update, or a check is already waiting to start.
pub fn check_now() -> bool {
    CHECK_NOW.get().is_some_and(|ask| ask.try_send(()).is_ok())
}

/// Install the downloaded nightly and restart into it, with the install off the UI thread.
/// If it fails breve keeps running as it was, says so, and opens the release's page.
pub fn restart(island: &mut Island, cx: &mut Context<Island>) {
    let Some(version) = ready() else {
        return;
    };
    if !way().installs() {
        open_page(version, cx);
        return;
    }
    if INSTALLING.swap(true, Ordering::Relaxed) {
        return;
    }
    let path = dir().map(|dir| dir.join(version.file_name(way())));
    let Some(path) = path.log_err() else {
        INSTALLING.store(false, Ordering::Relaxed);
        return;
    };
    if let Way::Package(_) = way() {
        show(island, Check::Installing, cx);
    }
    // A thread of its own: a password prompt can stay up for as long as it likes.
    let (done, installed) = async_channel::bounded(1);
    let spawned = std::thread::Builder::new()
        .name("update-install".into())
        .spawn(move || done.send_blocking(install(&path)).log_err());
    spawned.log_err();
    cx.spawn(async move |island, cx| {
        match installed.recv().await.map_err(io::Error::other) {
            Ok(Ok(Installed::Yes)) => {
                RESTARTING.store(true, Ordering::Relaxed);
                cx.update(|cx| cx.quit());
                return;
            }
            Ok(Ok(Installed::Dismissed)) => log("update: the password prompt was closed"),
            Ok(Err(err)) | Err(err) => {
                Err::<(), _>(err).log_err();
                island
                    .update(cx, |island, cx| {
                        show(island, Check::InstallFailed, cx);
                        open_page(version, cx);
                    })
                    .log_err();
            }
        }
        INSTALLING.store(false, Ordering::Relaxed);
    })
    .detach();
}

/// Say on the island where a check or an install stands.
pub(crate) fn show(island: &mut Island, check: Check, cx: &mut Context<Island>) {
    let event = hud::Event::UpdateCheck(check);
    island.update_hud(cx, |hud, mode, cx| hud.show(event, mode, cx));
}

fn open_page(version: Nightly, cx: &App) {
    let page = format!("{RELEASE_PAGE}{version}");
    cx.background_executor()
        .spawn(async move {
            if !os::open_path(Path::new(&page)) {
                log(&format!("open {page} failed"));
            }
        })
        .detach();
}

/// The newest nightly newer than `current`, if there is one, downloaded and checked unless it
/// has to be installed by hand.
fn check(current: Nightly) -> io::Result<Option<Nightly>> {
    let list = get(API, RELEASES, LIST_LIMIT)
        .ok_or_else(|| io::Error::other("couldn't list the releases"))?;
    let Some(file) = way().asset() else {
        let newest = update::newest(&list, current, update::LINUX);
        return Ok(newest.map(|offer| offer.version));
    };
    let Some(offer) = update::newest(&list, current, file) else {
        return Ok(None);
    };
    let name = offer.version.file_name(way());
    let dir = dir()?;
    // Only the newest is kept: older downloads and their partial files go.
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let file = entry.file_name();
            if file != name.as_str() && file != format!("{name}.part").as_str() {
                fs::remove_file(entry.path()).missing_ok().log_err();
            }
        }
    }
    let small = |asset: &Asset, limit: usize| {
        let (host, path) = split_url(&asset.url, API)
            .ok_or_else(|| io::Error::other("an odd checksum address"))?;
        get(host, path, limit).ok_or_else(|| io::Error::other("couldn't get the checksums"))
    };
    let sums = small(&offer.sums, 64 << 10)?;
    signature::check(offer.version, &sums, &small(&offer.signature, 1 << 10)?)?;
    let sha256 = update::sha256_of(&String::from_utf8_lossy(&sums), file)
        .ok_or_else(|| io::Error::other("no checksum for the download"))?;
    let (host, path) = split_url(&offer.exe.url, API)
        .ok_or_else(|| io::Error::other("an odd download address"))?;
    Pinned {
        label: "the update",
        host: host.to_string(),
        path: path.to_string(),
        size: offer.exe.size,
        sha256,
        file: Path::new(way().folder()).join(name).display().to_string(),
    }
    .download(&|_| {}, &AtomicBool::new(false))?;
    Ok(Some(offer.version))
}

/// A small GET, following redirects.
fn get(host: &str, path: &str, limit: usize) -> Option<Vec<u8>> {
    let (mut host, mut path) = (host.to_string(), path.to_string());
    for _ in 0..=MAX_REDIRECTS {
        match http::get(&host, &path, limit) {
            Response::Body(body) => return Some(body),
            Response::Redirect(to) => {
                let (next_host, next_path) = split_url(&to, &host)?;
                (host, path) = (next_host.to_string(), next_path.to_string());
            }
            Response::Missing | Response::Failed => return None,
        }
    }
    None
}

fn old(exe: &Path) -> PathBuf {
    exe.with_extension("exe.old")
}

/// Install `new` over the running breve, asking for a password where its place takes one.
fn install(new: &Path) -> io::Result<Installed> {
    let installed = match way() {
        Way::Swap(_) => match swap(new) {
            Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
                os::update::swap_as_admin(new, &exe::path()?)
            }
            swapped => swapped.map(|()| Installed::Yes),
        },
        Way::Package(package) => os::update::install_package(package, new),
        Way::Page => Err(io::ErrorKind::Unsupported.into()),
    }?;
    if installed == Installed::Yes {
        fs::remove_file(new).missing_ok().log_err();
    }
    Ok(installed)
}

/// Put `new` where the running exe is. Windows lets a running exe be renamed, not replaced, so
/// it steps aside first (and is deleted at the next start); on failure it is put back.
fn swap(new: &Path) -> io::Result<()> {
    let exe = exe::path()?;
    let old = old(&exe);
    fs::remove_file(&old).missing_ok()?;
    fs::rename(&exe, &old)?;
    if let Err(err) = fs::copy(new, &exe).and_then(|_| os::update::make_runnable(&exe)) {
        // A failed copy can leave part of the new exe behind, which the rename back can't replace.
        fs::remove_file(&exe).missing_ok().log_err();
        fs::rename(&old, &exe).log_err();
        return Err(err);
    }
    fs::remove_file(new).missing_ok().log_err();
    Ok(())
}

/// Start the exe now in place, with this one's arguments, to take over once this one exits.
fn relaunch() -> io::Result<()> {
    Command::new(exe::path()?)
        .args(std::env::args_os().skip(1))
        .env(config::REPLACES, std::process::id().to_string())
        .spawn()
        .map(drop)
}
