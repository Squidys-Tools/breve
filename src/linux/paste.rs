//! Putting things on the clipboard, through the clipboard watcher's own connection. Pasting
//! and typing keys into another app aren't here: Wayland lets no app send keys to another.

use std::path::PathBuf;

use super::HWND;
use super::clipboard::{self, Copy, wayland};
use super::shell::file_uri;
use crate::log::LogErr;
use model::clipboard::{Content, fingerprint};
use model::dib;

pub enum Data {
    Text(String),
    Files(Vec<PathBuf>),
    /// `CF_DIB` bytes (see `model::dib::encode`), as the history keeps them on every platform.
    Dib(Vec<u8>),
}

/// Put `data` on the clipboard, in place of what is there. Waits on the compositor the first
/// time: call it from a worker thread.
pub fn put(data: &Data) -> bool {
    place(data, true)
}

/// As [`put`], for one of several pasted in a row: breve's own history doesn't keep it.
pub fn put_unrecorded(data: &Data) -> bool {
    place(data, false)
}

fn place(data: &Data, recorded: bool) -> bool {
    let Some(wayland) = wayland() else {
        return false;
    };
    let (mimes, bytes, copy): (&[&str], _, _) = match data {
        Data::Text(text) => {
            let mimes = &["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];
            (
                mimes,
                text.clone().into_bytes(),
                copy(Content::Text(text.clone()), None),
            )
        }
        Data::Files(files) => {
            let list: String = files.iter().map(|f| file_uri(f) + "\r\n").collect();
            (
                &["text/uri-list"],
                list.into_bytes(),
                copy(Content::Files(files.clone()), None),
            )
        }
        Data::Dib(bytes) => {
            let Some(image) = dib::decode(bytes) else {
                return false;
            };
            let Some(png) = png(&image) else {
                return false;
            };
            let content = Content::Image {
                width: image.width,
                height: image.height,
                hash: fingerprint(&image.pixels),
            };
            (&["image/png"], png, copy(content, Some(image)))
        }
    };
    let put = wayland.offer(mimes, bytes);
    if put && recorded {
        clipboard::report(copy);
    }
    put
}

/// Whether keys can be typed into another app here.
pub const TYPES: bool = false;

pub fn paste_into(_previous: HWND) -> bool {
    false
}

pub fn type_into(_previous: HWND, _text: &str) -> bool {
    false
}

/// Wait for the app the launcher came from to have the caret again, for `typing::replace`.
pub fn bring_back(_previous: HWND) -> bool {
    super::typing::app_is_back()
}

fn copy(content: Content, pixels: Option<dib::Rgba>) -> Copy {
    Copy {
        content,
        pixels,
        app: None,
    }
}

fn png(image: &dib::Rgba) -> Option<Vec<u8>> {
    let buffer = image::RgbaImage::from_raw(image.width, image.height, image.pixels.clone())?;
    let mut png = std::io::Cursor::new(Vec::new());
    buffer
        .write_to(&mut png, image::ImageFormat::Png)
        .log_err()?;
    Some(png.into_inner())
}
