//! A file's picture for its chip: the system's thumbnail or icon (`os::thumbnail`), or a PDF's
//! first page.
//!
//! Asking can read the file and wake a thumbnail handler, which takes a while for a video or a
//! cold network path, so call it from a worker thread, never the UI thread.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{App, RenderImage};
use image::{Frame, RgbaImage};
use model::transform::Kind;

/// What [`resolve`] learns of a path: whether it is a folder, its size, and its picture.
pub type Resolved = (PathBuf, bool, Option<u64>, Option<Arc<RenderImage>>);

/// Whether each path is a folder, its size, and its picture about `size` physical pixels square,
/// learnt on a worker thread of its own (the shell wants COM there) and sent back one path at a
/// time.
pub fn resolve(paths: Vec<PathBuf>, size: i32) -> async_channel::Receiver<Resolved> {
    let (tx, rx) = async_channel::unbounded();
    std::thread::spawn(move || {
        crate::os::with_mta(|| {
            for path in paths {
                let meta = path.metadata().ok();
                let is_dir = meta.as_ref().is_some_and(std::fs::Metadata::is_dir);
                let bytes = meta.map(|meta| meta.len());
                let icon = load(&path, size);
                if tx.send_blocking((path, is_dir, bytes, icon)).is_err() {
                    break;
                }
            }
        })
    });
    rx
}

/// The picture for `path`, about `size` physical pixels square. Call inside
/// [`crate::os::with_mta`].
pub fn load(path: &Path, size: i32) -> Option<Arc<RenderImage>> {
    pixels(path, size).map(render)
}

/// The shell's icon for a parsing name (an AppsFolder id among them), about `size` physical
/// pixels square. Call inside [`crate::os::with_mta`].
pub fn load_parsing_name(parsing_name: &str, size: i32) -> Option<Arc<RenderImage>> {
    crate::os::thumbnail::parsing_name(parsing_name, size).map(render)
}

/// Like [`load`], cropped to `aspect` (width over height) about its centre, and blurred by
/// `sigma` pixels if given: drawn large, a small blurred one is a soft wash of the picture's
/// colours (the waiting Transform cards). Cropped here because GPUI rounds a covering image's
/// overflowing bounds, not the box it is clipped to.
pub fn load_cover(
    path: &Path,
    size: i32,
    aspect: f32,
    sigma: Option<f32>,
) -> Option<Arc<RenderImage>> {
    let p = pixels(path, size)?;
    let (w, h) = (p.width() as f32, p.height() as f32);
    let (cw, ch) = if w / h > aspect {
        (h * aspect, h)
    } else {
        (w, w / aspect)
    };
    let (cw, ch) = ((cw as u32).max(1), (ch as u32).max(1));
    let x = (p.width() - cw.min(p.width())) / 2;
    let y = (p.height() - ch.min(p.height())) / 2;
    let cropped = image::imageops::crop_imm(&p, x, y, cw, ch).to_image();
    Some(render(match sigma {
        Some(sigma) => image::imageops::blur(&cropped, sigma),
        None => cropped,
    }))
}

/// A PDF is drawn by pdfium: the shell's thumbnail for one comes from whatever PDF app is the
/// default, which most PCs have none of, so it would answer with a generic icon.
fn pixels(path: &Path, size: i32) -> Option<RgbaImage> {
    if Kind::of(path) == Kind::Pdf
        && let Some(page) = crate::transform::pdf::first_page(path, size)
    {
        return Some(page);
    }
    crate::os::thumbnail::file(path, size)
}

pub(crate) fn render(pixels: RgbaImage) -> Arc<RenderImage> {
    Arc::new(RenderImage::new(vec![Frame::new(pixels)]))
}

/// Free chip pictures' textures in the window's atlas, which otherwise keeps them. Deferred:
/// inside a window's event handler GPUI has lent the window out, and `drop_image` can't reach it.
pub fn forget(icons: Vec<Arc<RenderImage>>, cx: &mut App) {
    if !icons.is_empty() {
        cx.defer(move |cx| {
            for icon in icons {
                cx.drop_image(icon, None);
            }
        });
    }
}
