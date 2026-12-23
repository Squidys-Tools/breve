//! The Copy text kit's work off the UI thread: reading the displays, and the text on a part of
//! one or on a picture file.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::RenderImage;
use image::imageops::{self, FilterType};
use image::{Frame, GrayImage, RgbaImage};

use crate::log::LogErr;
use crate::os;
use crate::transform::background;
use model::float::Rect;
use model::screen_text::{Area, Grey, compose, enlarge, grey, prepare};

/// The text there was, if any, or what to tell the user.
pub(super) type Found = Result<Option<String>, String>;

/// `work` on a thread of its own, where the system's reader may be called; what it made comes over
/// the channel, which closes empty if it couldn't.
pub(super) fn on_a_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> async_channel::Receiver<T> {
    let (sender, receiver) = async_channel::bounded(1);
    std::thread::Builder::new()
        .name("breve-copy-text".into())
        .spawn(move || {
            // Nobody hears it once the picking is over.
            sender.send_blocking(os::with_mta(work)).ok();
        })
        .log_err();
    receiver
}

/// What each of `displays` shows now, if there is a reader for the text on them.
pub(super) fn screens(displays: Vec<Rect>) -> Result<Vec<Arc<RenderImage>>, String> {
    os::ocr::check()?;
    let shots = os::screen::read_all(&displays).map_err(|err| {
        crate::log(&format!("copy text can't read the screen: {err}"));
        "The desktop didn't share the screen".to_owned()
    })?;
    (shots.into_iter())
        .map(|(width, height, bgra)| {
            RgbaImage::from_raw(width, height, bgra)
                .map(|buffer| Arc::new(RenderImage::new(vec![Frame::new(buffer)])))
                .ok_or_else(|| "The screen couldn't be read".to_owned())
        })
        .collect()
}

/// The text on `area` of a display.
pub(super) fn part(picture: &RenderImage, area: Area, breaks: bool) -> Found {
    let bgra = picture.as_bytes(0).unwrap_or_default();
    let width = u32::try_from(picture.size(0).width.0).unwrap_or(0);
    text(grey(bgra, width, area), breaks)
}

/// The text on each of the picture files, one after another. One that can't be read is an error
/// only if none has text.
pub(super) fn pictures(paths: &[PathBuf], breaks: bool) -> Found {
    let mut texts = Vec::new();
    let mut failed = None;
    for path in paths {
        match picture(path, breaks) {
            Ok(found) => texts.extend(found),
            Err(why) => failed = Some(why),
        }
    }
    match failed {
        Some(why) if texts.is_empty() => Err(why),
        Some(_) | None => Ok((!texts.is_empty()).then(|| texts.join("\n\n"))),
    }
}

/// The text on one picture file.
pub(crate) fn picture(path: &Path, breaks: bool) -> Found {
    let decoded = background::decode(path).map_err(|err| err.to_string())?;
    let mut pixels = decoded.into_rgba8();
    // See-through parts are white: what a picture with none behind it is shown on.
    for pixel in pixels.pixels_mut() {
        let [r, g, b, a] = pixel.0.map(u32::from);
        let on_white = |channel: u32| ((channel * a + 255 * (255 - a)) / 255) as u8;
        pixel.0 = [on_white(b), on_white(g), on_white(r), 255];
    }
    let (width, height) = pixels.dimensions();
    let whole = Area {
        left: 0,
        top: 0,
        width,
        height,
    };
    text(grey(pixels.as_raw(), width, whole), breaks)
}

fn text(picture: Grey, breaks: bool) -> Found {
    let picture = prepare(picture);
    let scale = enlarge(picture.width, picture.height, os::ocr::most());
    let scaled = |side: u32| ((side as f32 * scale) as u32).max(1);
    let (width, height) = (scaled(picture.width), scaled(picture.height));
    let Some(pixels) = GrayImage::from_raw(picture.width, picture.height, picture.pixels) else {
        return Ok(None);
    };
    let picture = Grey {
        width,
        height,
        pixels: imageops::resize(&pixels, width, height, FilterType::CatmullRom).into_raw(),
    };
    let text = compose(os::ocr::read(&picture)?, breaks);
    Ok((!text.trim().is_empty()).then_some(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the system's own reader makes of a sample, so on a machine without one it is skipped,
    /// unless `BREVE_LIVE_TESTS` is set (CI).
    fn assert_read(sample: &str, expected: &str) {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/kits/copy_text");
        let found = os::with_mta(|| {
            os::ocr::check()?;
            pictures(&[folder.join(sample)], true)
        });
        match found {
            Ok(text) => assert_eq!(text.as_deref(), Some(expected)),
            Err(why) => {
                assert!(std::env::var_os("BREVE_LIVE_TESTS").is_none(), "{why}");
                eprintln!("skipped: {why}");
            }
        }
    }

    #[test]
    fn code_on_a_dark_ground_is_read_as_it_stands() {
        assert_read(
            "code.png",
            "fn total(items) {\n    let mut sum = 0;\n    for item in items {\n        \
             sum = sum + item;\n    }\n    return sum;\n}",
        );
    }

    #[test]
    fn a_tables_cells_are_parted_and_its_lone_digits_kept() {
        assert_read(
            "table.png",
            "Item\tHours\tPrice\nDesign review\t4\t$320\nIcon set\t11\t$880\nHandover\t2\t$160",
        );
    }
}
