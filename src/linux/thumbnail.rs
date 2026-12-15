//! A file's picture for its chip, and an app's icon for the launcher. No thumbnailer is asked
//! yet: pictures `image` can read are decoded and shrunk here, and everything else has none.

use std::path::Path;

use image::RgbaImage;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Tree};

/// `path`'s picture about `size` physical pixels square, as BGRA with straight alpha.
pub fn file(path: &Path, size: i32) -> Option<RgbaImage> {
    let side = u32::try_from(size).ok()?;
    if path.extension().is_some_and(|extension| extension == "svg") {
        return svg(path, side);
    }
    let decoded = (image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?)
    .decode()
    .ok()?;
    Some(bgra(decoded.thumbnail(side, side).into_rgba8()))
}

/// The icon of the app with this desktop file id (the launcher's entry id).
pub fn parsing_name(parsing_name: &str, size: i32) -> Option<RgbaImage> {
    let side = u32::try_from(size).ok()?;
    file(&super::apps::icon_file(parsing_name, side)?, size)
}

/// An SVG drawn `side` pixels square, its aspect kept.
fn svg(path: &Path, side: u32) -> Option<RgbaImage> {
    let tree = Tree::from_data(&std::fs::read(path).ok()?, &Options::default()).ok()?;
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
