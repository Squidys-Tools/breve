//! A file's picture for its chip, and an app's icon for the launcher. Pictures `image` can read are
//! decoded and shrunk here; of the rest, those the desktop has a thumbnailer for are drawn by it.

use std::path::Path;

use image::RgbaImage;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Resolvers, Tree};

use super::filetype;

/// `path`'s picture about `size` physical pixels square, as BGRA with straight alpha.
pub fn file(path: &Path, size: i32) -> Option<RgbaImage> {
    let side = u32::try_from(size).ok()?;
    if path.extension().is_some_and(|extension| extension == "svg") {
        return svg(path, side);
    }
    let decoded = (image::ImageReader::open(path).ok()?)
        .with_guessed_format()
        .ok()?
        .decode()
        .ok();
    let decoded = match decoded {
        Some(decoded) => decoded,
        None => image::load_from_memory(&filetype::thumbnail(path, side)?).ok()?,
    };
    Some(bgra(decoded.thumbnail(side, side).into_rgba8()))
}

/// The file's own picture, or None where it would be the icon of its kind.
pub fn picture(path: &Path, size: i32) -> Option<RgbaImage> {
    file(path, size)
}

/// The same for files whose [`icon`]s are.
pub fn icon_key(path: &Path, is_folder: bool) -> String {
    filetype::icon_key(path, is_folder)
}

/// The icon of a file of this kind, whatever is in it.
pub fn icon(path: &Path, is_folder: bool, size: i32) -> Option<RgbaImage> {
    let side = u32::try_from(size).ok()?;
    file(&filetype::icon(path, is_folder, side)?, size)
}

/// The icon of the app with this desktop file id (the launcher's entry id).
pub fn parsing_name(parsing_name: &str, size: i32) -> Option<RgbaImage> {
    let side = u32::try_from(size).ok()?;
    file(&super::apps::icon_file(parsing_name, side)?, size)
}

/// An SVG drawn `side` pixels square, its aspect kept.
fn svg(path: &Path, side: u32) -> Option<RgbaImage> {
    let tree = Tree::from_data(
        &std::fs::read(path).ok()?,
        &Options::default(),
        &Resolvers::default(),
    )
    .ok()?;
    let mut pixmap = Pixmap::new(side, side)?;
    let size = tree.size();
    let scale = side as f32 / size.width().max(size.height());
    let shift = |length: f32| (side as f32 - length * scale) / 2.0;
    let transform = Transform::from_row(
        scale,
        0.0,
        0.0,
        scale,
        shift(size.width()),
        shift(size.height()),
    );
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let mut pixels = RgbaImage::from_raw(side, side, pixmap.take())?;
    // tiny-skia's pixels are premultiplied; GPUI's are straight.
    for pixel in pixels.pixels_mut() {
        let [red, green, blue, alpha] = pixel.0;
        if alpha > 0 && alpha < 255 {
            let straight =
                |channel: u8| (u16::from(channel) * 255 / u16::from(alpha)).min(255) as u8;
            pixel.0 = [straight(red), straight(green), straight(blue), alpha];
        }
    }
    Some(bgra(pixels))
}

/// GPUI's images are BGRA, whatever the buffer's type says.
fn bgra(mut pixels: RgbaImage) -> RgbaImage {
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    pixels
}
