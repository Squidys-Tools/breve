//! Updating a nightly build in place: a check at launch, every 4 hours and when the tray icon's
//! menu asks, a quiet download of the newer exe, then the swap when the user restarts into it
//! (from the settings page's About, which a click on the HUD opens, or the tray icon's menu), or
//! at the next launch. Only a nightly updates: a local or CI build carries no release version.
//! The rules are in `model::update`.

use std::fs;
use std::io;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use gpui::{App, Entity};

use crate::autostart::RegString;
use crate::log::{LogErr, MissingOk};
use crate::os::http::{self, Response};
use crate::transform::fetch::{self, Pinned};
use crate::{Island, config, exe, hud, log, os};
use model::download::split_url;
use model::update::{self, Check, Nightly};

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

/// How this breve gets a newer one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// By swapping its own file for this one of the release's.
    Swap(&'static str),
    /// A package manager put it there, and has to replace it: the release's page has the packages.
    Package,
}

#[cfg(windows)]
pub fn way() -> Way {
    Way::Swap(update::PORTABLE)
}

#[cfg(target_os = "linux")]
pub fn way() -> Way {
    static WAY: OnceLock<Way> = OnceLock::new();
    *WAY.get_or_init(|| {
        if std::env::current_exe().is_ok_and(|exe| exe::appimage(&exe).is_some()) {
            Way::Swap(update::APPIMAGE)
        } else if exe::path().is_ok_and(|exe| exe.starts_with("/usr/bin")) {
            Way::Package
        } else {
            Way::Swap(update::LINUX)
        }
    })
}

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

/// The folder downloads wait in, under [`fetch::root`]. An AppImage and a bare binary can't take
/// each other's place, so each has its own.
fn folder() -> &'static str {
    match way() {
        Way::Swap(update::APPIMAGE) => "update-appimage",
        Way::Swap(_) | Way::Package => "update",
    }
}

fn dir() -> io::Result<PathBuf> {
    Ok(fetch::root()?.join(folder()))
}

/// The newest downloaded nightly newer than `current`, with its file.
fn downloaded(current: Nightly) -> Option<(Nightly, PathBuf)> {
    fs::read_dir(dir().ok()?)
        .ok()?
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let version = Nightly::from_file_name(path.file_name()?.to_str()?)?;
            (version > current).then_some((version, path))
        })
        .max_by_key(|(version, _)| *version)
}

/// At launch, before anything starts: a nightly downloaded earlier and never restarted into is
/// installed now, and started in this one's place with the same arguments. True if it was.
pub fn install_downloaded() -> bool {
    let Some(current) = running() else {
        return false;
    };
    if !is_enabled() || way() == Way::Package {
        return false;
    }
    let Some((version, path)) = downloaded(current) else {
        return false;
    };
    log(&format!("update: installing {version} at launch"));
    install(&path).log_err().is_some() && relaunch().log_err().is_some()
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
/// If it fails breve keeps running as it was. A packaged breve opens the release's page instead.
pub fn restart(cx: &mut App) {
    let Some(version) = ready() else {
        return;
    };
    if way() == Way::Package {
        let page = format!("{RELEASE_PAGE}{version}");
        cx.background_executor()
            .spawn(async move {
                if !os::open_path(Path::new(&page)) {
                    log(&format!("open {page} failed"));
                }
            })
            .detach();
        return;
    }
    if INSTALLING.swap(true, Ordering::Relaxed) {
        return;
    }
    let path = dir().map(|dir| dir.join(version.file_name()));
    let Some(path) = path.log_err() else {
        INSTALLING.store(false, Ordering::Relaxed);
        return;
    };
    let installing = cx
        .background_executor()
        .spawn(async move { install(&path) });
    cx.spawn(async move |cx| {
        let installed = installing.await;
        if installed.log_err().is_some() {
            RESTARTING.store(true, Ordering::Relaxed);
            cx.update(|cx| cx.quit());
        } else {
            INSTALLING.store(false, Ordering::Relaxed);
        }
    })
    .detach();
}

/// The newest nightly newer than `current`, if there is one, downloaded and checked unless its
/// package has to be installed by hand.
fn check(current: Nightly) -> io::Result<Option<Nightly>> {
    let list = get(API, RELEASES, LIST_LIMIT)
        .ok_or_else(|| io::Error::other("couldn't list the releases"))?;
    let file = match way() {
        Way::Swap(file) => file,
        Way::Package => {
            let newest = update::newest(&list, current, update::DEB);
            return Ok(newest.map(|offer| offer.version));
        }
    };
    let Some(offer) = update::newest(&list, current, file) else {
        return Ok(None);
    };
    let name = offer.version.file_name();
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
    let (sums_host, sums_path) = split_url(&offer.sums.url, API)
        .ok_or_else(|| io::Error::other("an odd checksum address"))?;
    let sums = get(sums_host, sums_path, 64 << 10)
        .ok_or_else(|| io::Error::other("couldn't get the checksums"))?;
    let sha256 = update::sha256_of(&String::from_utf8_lossy(&sums), file)
        .ok_or_else(|| io::Error::other("no checksum for the exe"))?;
    let (host, path) = split_url(&offer.exe.url, API)
        .ok_or_else(|| io::Error::other("an odd download address"))?;
    Pinned {
        label: "the update",
        host: host.to_string(),
        path: path.to_string(),
        size: offer.exe.size,
        sha256,
        file: Path::new(folder()).join(name).display().to_string(),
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

/// Put `new` where the running exe is. Windows lets a running exe be renamed, not replaced, so
/// it steps aside first (and is deleted at the next start); on failure it is put back.
fn install(new: &Path) -> io::Result<()> {
    let exe = exe::path()?;
    let old = old(&exe);
    fs::remove_file(&old).missing_ok()?;
    fs::rename(&exe, &old)?;
    if let Err(err) = fs::copy(new, &exe).and_then(|_| runnable(&exe)) {
        // A failed copy can leave part of the new exe behind, which the rename back can't replace.
        fs::remove_file(&exe).missing_ok().log_err();
        fs::rename(&old, &exe).log_err();
        return Err(err);
    }
    fs::remove_file(new).missing_ok().log_err();
    Ok(())
}

#[cfg(unix)]
fn runnable(exe: &Path) -> io::Result<()> {
    fs::set_permissions(exe, fs::Permissions::from_mode(0o755))
}

#[cfg(windows)]
fn runnable(_exe: &Path) -> io::Result<()> {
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
