//! Screenshots to the shelf: an image a capture tool copies (Win+Shift+S) is saved as a PNG in
//! topsy's `screenshots` folder and parked, ready to drag out. The clipboard watcher spots the
//! captures; a thread of this module's own encodes and saves them, and clears out old ones once
//! at startup. The rules are in `model::screenshot`.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::autostart::RegString;
use crate::log::{LogErr, MissingOk};
use crate::win32::clipboard::SCREENSHOTS;
use model::dib::Rgba;
use model::screenshot::{Stamp, file_name, stale};

const ENABLED: RegString<'static> = RegString::new(r"Software\topsy", "Screenshots");

/// On unless switched off (`Screenshots` = `off`).
pub fn is_enabled() -> bool {
    ENABLED.value().as_deref() != Some("off")
}

pub fn set_enabled(on: bool) -> windows::core::Result<()> {
    if on {
        ENABLED.remove()?;
    } else {
        ENABLED.set("off")?;
    }
    SCREENSHOTS.store(on, Ordering::Relaxed);
    Ok(())
}

/// Start the thread that saves captures in `dir`, after it deletes the old ones not in `kept`
/// (the shelf's and the basket's files; `None` when they aren't saved, so nothing is known to
/// be unused). Captures go in on the sender; saved files come out.
pub fn start(
    dir: PathBuf,
    kept: Option<Vec<PathBuf>>,
) -> (
    async_channel::Sender<Rgba>,
    async_channel::Receiver<PathBuf>,
) {
    let (shots, taken) = async_channel::unbounded::<Rgba>();
    let (saved, heard) = async_channel::unbounded();
    let spawned = std::thread::Builder::new()
        .name("topsy-screenshots".into())
        .spawn(move || {
            if let Some(kept) = kept {
                sweep(&dir, &kept);
            }
            while let Ok(image) = taken.recv_blocking() {
                match save(&dir, image) {
                    Ok(path) => {
                        saved.send_blocking(path).log_err();
                    }
                    Err(err) => eprintln!("topsy: could not save a screenshot: {err}"),
                }
            }
        });
    if let Err(err) = spawned {
        eprintln!("topsy: screenshots won't reach the shelf: {err}");
    }
    (shots, heard)
}

fn save(dir: &Path, image: Rgba) -> std::io::Result<PathBuf> {
    let buffer = image::RgbaImage::from_raw(image.width, image.height, image.pixels)
        .ok_or_else(|| std::io::Error::other("the pixels don't fill the image"))?;
    let mut png = Vec::new();
    buffer
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(std::io::Error::other)?;
    std::fs::create_dir_all(dir)?;
    let path = dir.join(file_name(stamp(), |name| dir.join(name).exists()));
    // Through a temp file, so a kill never leaves half a picture under the real name.
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, &png)?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

fn stamp() -> Stamp {
    let now = unsafe { GetLocalTime() };
    Stamp {
        year: now.wYear,
        month: now.wMonth as u8,
        day: now.wDay as u8,
        hour: now.wHour as u8,
        minute: now.wMinute as u8,
        second: now.wSecond as u8,
    }
}

fn sweep(dir: &Path, kept: &[PathBuf]) {
    let Ok(files) = std::fs::read_dir(dir) else {
        return;
    };
    let aged = files
        .filter_map(Result::ok)
        .filter_map(|file| {
            let metadata = file.metadata().ok()?;
            let age = (metadata.is_file().then_some(metadata))?
                .modified()
                .ok()?
                .elapsed()
                .ok()?;
            Some((file.path(), age))
        })
        .collect();
    for path in stale(aged, kept) {
        std::fs::remove_file(path).missing_ok().log_err();
    }
}
