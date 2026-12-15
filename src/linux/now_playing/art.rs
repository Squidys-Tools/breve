//! A track's art, read from the file its MPRIS player names: the notch's small square, the
//! expanded floating player's cover, and the colour the level bars take from it.

use std::path::Path;
use std::sync::Arc;

use gpui::RenderImage;
use image::imageops::FilterType;
use image::{Frame, RgbaImage};

/// A track's art, the larger cover the expanded floating player shows, and the colour Now
/// Playing's bars take from it.
#[derive(Clone)]
pub struct Art {
    pub image: Arc<RenderImage>,
    pub cover: Arc<RenderImage>,
    pub accent: Option<[u8; 3]>,
}

/// The art's shorter side in physical pixels: in the notch's player, and as the cover.
#[derive(Clone, Copy)]
pub struct ArtSizes {
    pub art: u32,
    pub cover: u32,
}

/// The art in the image file at `path`, at both sizes, decoded once.
pub(super) fn read(path: &Path, sizes: ArtSizes) -> Option<Art> {
    let decoded = image::open(path).ok()?.into_rgba8();
    let image = square(&decoded, sizes.art);
    let accent = model::levels::accent(image.as_raw());
    let cover = match square(&decoded, sizes.cover) {
        // A small picture is never scaled up, so both come out the same.
        cover if cover.width() == image.width() => None,
        cover => Some(cover),
    };
    let image = Arc::new(RenderImage::new(vec![Frame::new(image)]));
    let cover = cover.map_or_else(
        || image.clone(),
        |cover| Arc::new(RenderImage::new(vec![Frame::new(cover)])),
    );
    Some(Art {
        image,
        cover,
        accent,
    })
}

/// The picture scaled down (never up) so its shorter side is `size`, cropped to a centred
/// square, in GPUI's BGRA order.
fn square(decoded: &RgbaImage, size: u32) -> RgbaImage {
    let (w, h) = decoded.dimensions();
    let side = w.min(h).max(1);
    let (left, top) = (w.saturating_sub(side) / 2, h.saturating_sub(side) / 2);
    let cropped = image::imageops::crop_imm(decoded, left, top, side, side);
    let mut square = match size < side {
        true => image::imageops::resize(&*cropped, size, size, FilterType::Triangle),
        false => cropped.to_image(),
    };
    for pixel in square.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    square
}
