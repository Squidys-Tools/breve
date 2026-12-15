//! A file's picture for its chip. No thumbnailer is asked yet: pictures `image` can read are
//! decoded and shrunk here, and everything else has none.

use std::path::Path;

use image::RgbaImage;

/// `path`'s picture about `size` physical pixels square, as BGRA with straight alpha.
pub fn file(path: &Path, size: i32) -> Option<RgbaImage> {
    let side = u32::try_from(size).ok()?;
    let decoded = (image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?)
    .decode()
    .ok()?;
    let mut pixels = decoded.thumbnail(side, side).into_rgba8();
    // GPUI's images are BGRA, whatever the buffer's type says.
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(pixels)
}

/// App icons by id are a Windows shell idea.
pub fn parsing_name(_parsing_name: &str, _size: i32) -> Option<RgbaImage> {
    None
}
