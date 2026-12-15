//! The picture behind the lock screen: what the saved choice loads into, and how each kind is
//! drawn at a screen's size.

use std::path::{Path, PathBuf};

use image::imageops::{self, FilterType};
use image::{DynamicImage, RgbaImage};
use model::lock_background::{self, Background};
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

use super::shapes::{Cover, backdrop};

/// A photo is kept no larger than the biggest screen it could fill.
const LARGEST: (u32, u32) = (3840, 2160);

/// What a saved choice became once its file was read.
pub(super) enum Loaded {
    Cover,
    Gradient([[u8; 3]; 4]),
    Photo(RgbaImage),
    /// The video, and the FFmpeg that plays it.
    Video(PathBuf, PathBuf),
}

impl Loaded {
    /// The choice's file, read; the cover again (and a word on stderr) if that can't be done.
    pub(super) fn from(background: &Background) -> Self {
        match background {
            Background::Cover => Loaded::Cover,
            Background::Gradient(path) => match photo(Path::new(path)) {
                Ok(image) => Loaded::Gradient(colours(&image)),
                Err(err) => fallback(path, &err),
            },
            Background::Photo(path) => match photo(Path::new(path)) {
                Ok(image) => Loaded::Photo(image),
                Err(err) => fallback(path, &err),
            },
            Background::Video(path) => match super::video::program() {
                Some(ffmpeg) if Path::new(path).is_file() => {
                    Loaded::Video(PathBuf::from(path), ffmpeg)
                }
                Some(_) => fallback(path, "the file isn't there"),
                None => fallback(
                    path,
                    "FFmpeg isn't downloaded (run breve --lock-background video <file>)",
                ),
            },
        }
    }
}

fn fallback(path: &str, why: &str) -> Loaded {
    eprintln!("breve: no lock screen background from {path}: {why}");
    Loaded::Cover
}

/// A photo, read and kept to a size a screen can use.
pub(super) fn photo(path: &Path) -> Result<RgbaImage, String> {
    let image = image::open(path).map_err(|err| err.to_string())?;
    let image = if image.width() > LARGEST.0 || image.height() > LARGEST.1 {
        image.thumbnail(LARGEST.0, LARGEST.1)
    } else {
        image
    };
    Ok(image.to_rgba8())
}

/// The colours a photo gives a gradient.
pub(super) fn colours(image: &RgbaImage) -> [[u8; 3]; 4] {
    let small = DynamicImage::ImageRgba8(image.clone())
        .thumbnail(64, 64)
        .to_rgba8();
    let pixels = small.pixels().map(|pixel| [pixel[0], pixel[1], pixel[2]]);
    lock_background::corners(lock_background::palette(pixels))
}

/// What is drawn behind, as the painter is handed it.
#[derive(Clone, Copy)]
pub(super) enum Behind<'a> {
    /// A quiet dark gradient.
    Plain,
    /// The player's cover, blurred.
    Cover(&'a Cover),
    Gradient([[u8; 3]; 4]),
    Photo(&'a RgbaImage),
    /// The latest frame of a video, as large as it was decoded.
    Frame(&'a Pixmap),
}

/// `behind` at `width` by `height`: a new picture, ready to have the frame drawn over it.
pub(super) fn render(behind: Behind, width: u32, height: u32) -> Option<Pixmap> {
    match behind {
        Behind::Plain => gradient(
            width,
            height,
            [[44, 46, 80], [30, 32, 56], [18, 18, 28], [10, 10, 16]],
        ),
        Behind::Cover(cover) => backdrop(&cover.pixmap, width, height),
        Behind::Gradient(corners) => gradient(width, height, corners),
        Behind::Photo(image) => fitted(image, width, height),
        Behind::Frame(frame) => stretched(frame, width, height),
    }
}

/// A smooth blend of the four corners: drawn small, then enlarged, which is as smooth and a
/// good deal cheaper.
fn gradient(width: u32, height: u32, corners: [[u8; 3]; 4]) -> Option<Pixmap> {
    const SMALL: u32 = 96;
    let small_height = (SMALL * height / width.max(1)).max(8);
    let mut small = Pixmap::new(SMALL, small_height)?;
    let (steps_x, steps_y) = ((SMALL - 1) as f32, (small_height - 1) as f32);
    for (index, pixel) in small.pixels_mut().iter_mut().enumerate() {
        let (x, y) = (index as u32 % SMALL, index as u32 / SMALL);
        let [r, g, b] = lock_background::mesh(corners, x as f32 / steps_x, y as f32 / steps_y);
        *pixel = tiny_skia::PremultipliedColorU8::from_rgba(r, g, b, 255)?;
    }
    stretched(&small, width, height)
}

/// `pixmap` smoothly enlarged or shrunk to `width` by `height`.
pub(super) fn stretched(pixmap: &Pixmap, width: u32, height: u32) -> Option<Pixmap> {
    if (pixmap.width(), pixmap.height()) == (width, height) {
        return Some(pixmap.clone());
    }
    let mut screen = Pixmap::new(width, height)?;
    screen.draw_pixmap(
        0,
        0,
        pixmap.as_ref(),
        &PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        },
        Transform::from_scale(
            width as f32 / pixmap.width() as f32,
            height as f32 / pixmap.height() as f32,
        ),
        None,
    );
    Some(screen)
}

/// The photo scaled to cover the screen, cropped at the edges that don't fit.
fn fitted(image: &RgbaImage, width: u32, height: u32) -> Option<Pixmap> {
    let (iw, ih) = (image.width() as f32, image.height() as f32);
    let fill = (width as f32 / iw).max(height as f32 / ih);
    let (crop_w, crop_h) = (
        ((width as f32 / fill).round() as u32).clamp(1, image.width()),
        ((height as f32 / fill).round() as u32).clamp(1, image.height()),
    );
    let (x, y) = ((image.width() - crop_w) / 2, (image.height() - crop_h) / 2);
    let cropped = imageops::crop_imm(image, x, y, crop_w, crop_h).to_image();
    let sized = imageops::resize(&cropped, width, height, FilterType::Triangle);
    let mut pixmap = Pixmap::new(width, height)?;
    let (target, _) = pixmap.data_mut().as_chunks_mut::<4>();
    for (target, pixel) in target.iter_mut().zip(sized.pixels()) {
        let [r, g, b, a] = pixel.0;
        let premultiply = |c: u8| ((u32::from(c) * u32::from(a) + 127) / 255) as u8;
        *target = [premultiply(r), premultiply(g), premultiply(b), a];
    }
    Some(pixmap)
}
