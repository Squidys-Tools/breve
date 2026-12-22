//! Remove background: BiRefNet run on the CPU in pure Rust, on-device and offline once its model
//! has been fetched. `model_status` and `download` drive the panel's "Get"; `remove` cuts the
//! subject out to a transparent PNG, and `cut` hands it back with the picture it came from.

mod birefnet;
mod deform;
mod ops;
mod store;
mod swin;
mod torch;
mod weights;

use std::fs;
use std::io::{self, BufWriter};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::imageops::{self, FilterType as Resample};
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};

use birefnet::BiRefNet;
pub use model::download::ModelStatus;
use model::matte;
use ops::{Map, check};

/// Kept loaded while a [`Hold`] lasts, so a batch parses the 440 MB once; let go with the last
/// hold, since an idle breve mustn't keep a gigabyte of weights.
static NET: Mutex<Option<BiRefNet>> = Mutex::new(None);
static HOLDS: AtomicUsize = AtomicUsize::new(0);

/// Keeps the model loaded between pictures until it is dropped.
pub struct Hold(());

pub fn hold() -> Hold {
    HOLDS.fetch_add(1, Ordering::SeqCst);
    Hold(())
}

impl Drop for Hold {
    fn drop(&mut self) {
        if HOLDS.fetch_sub(1, Ordering::SeqCst) == 1 {
            NET.lock().unwrap_or_else(|e| e.into_inner()).take();
        }
    }
}

pub fn model_status() -> ModelStatus {
    store::MODEL.status()
}

/// Fetches the model once over https (resuming a broken download), checks its SHA-256 and puts
/// it under `%LOCALAPPDATA%\breve\models`. Nothing else here touches the network.
pub fn download(progress: &dyn Fn(f32), cancel: &AtomicBool) -> io::Result<()> {
    store::MODEL.download(progress, cancel).map(drop)
}

/// A subject cut out of a picture, at the picture's full size: the picture upright, and the
/// subject's own colours with its alpha. Both straight RGBA.
pub struct Cut {
    pub width: u32,
    pub height: u32,
    pub original: RgbaImage,
    pub subject: RgbaImage,
}

/// Cuts the subject of `src` out onto transparency, at its full size, into the PNG `out`.
pub fn remove(
    src: &Path,
    out: &Path,
    progress: &dyn Fn(f32),
    cancel: &AtomicBool,
) -> io::Result<()> {
    let cut = cut(src, &|f| progress(f * 0.95), cancel)?;
    save_png(cut.subject, out)?;
    progress(1.0);
    Ok(())
}

/// Cuts the subject of `src` out, keeping the picture it came from.
pub fn cut(src: &Path, progress: &dyn Fn(f32), cancel: &AtomicBool) -> io::Result<Cut> {
    let image = decode(src)?;
    let (w, h) = (image.width(), image.height());
    let alpha = matte(&image, &|f| progress(f * 0.9), cancel)?;
    let original = image.to_rgba8();
    drop(image);
    let colours = foreground(&original, &alpha, cancel)?;
    let mut subject = RgbaImage::new(w, h);
    for (i, px) in subject.pixels_mut().enumerate() {
        let a = alpha[i] * original.as_raw()[i * 4 + 3] as f32 / 255.0;
        px.0 = [
            colours[0][i],
            colours[1][i],
            colours[2][i],
            (a * 255.0).round() as u8,
        ];
    }
    drop(colours);
    check(cancel)?;
    progress(1.0);
    Ok(Cut {
        width: w,
        height: h,
        original,
        subject,
    })
}

/// Writes `pixels` to the PNG `out`.
pub fn save_png(pixels: RgbaImage, out: &Path) -> io::Result<()> {
    let file = BufWriter::new(fs::File::create(out)?);
    let encoder = PngEncoder::new_with_quality(file, CompressionType::Fast, FilterType::Adaptive);
    DynamicImage::ImageRgba8(pixels)
        .write_with_encoder(encoder)
        .map_err(io::Error::other)
}

fn unsupported(err: image::ImageError) -> io::Error {
    crate::log(&format!("background: decode: {err}"));
    match err {
        image::ImageError::IoError(e) => e,
        image::ImageError::Unsupported(_) => io::Error::new(
            io::ErrorKind::Unsupported,
            "This image's format isn't supported",
        ),
        _ => io::Error::new(io::ErrorKind::InvalidData, "This image couldn't be read"),
    }
}

/// Decodes `src` upright, applying its EXIF orientation.
pub(crate) fn decode(src: &Path) -> io::Result<DynamicImage> {
    let reader = ImageReader::open(src)?.with_guessed_format()?;
    let mut decoder = reader.into_decoder().map_err(unsupported)?;
    let orientation = decoder.orientation().map_err(unsupported)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(unsupported)?;
    image.apply_orientation(orientation);
    Ok(image)
}

fn load() -> io::Result<BiRefNet> {
    let path = store::MODEL.path()?;
    if store::MODEL.status() != ModelStatus::Ready {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Get the background model first",
        ));
    }
    let bytes = fs::read(path)?;
    let mut weights = weights::Weights::parse(&bytes)?;
    drop(bytes);
    BiRefNet::load(&mut weights)
}

/// The network sees about `SIDE²` pixels, keeping the picture's shape (the dynamic model was
/// trained at every size from 256 to 2304): squeezing a wide photo into a square costs it the
/// detail along its long side.
const SIDE: usize = 1024;
/// The guided filter works at most at this long side; its coefficients are smooth, so they
/// are upscaled from there (He's fast guided filter) instead of costing a dozen full-size planes.
const GUIDE_SIDE: usize = 2048;

/// The network's input size for an image of `w × h`, both multiples of 32.
fn input_size(w: usize, h: usize) -> (usize, usize) {
    let scale = ((SIDE * SIDE) as f32 / (w * h) as f32).sqrt();
    let fit = |v: usize| ((v as f32 * scale / 32.0).round() as usize).max(1) * 32;
    (fit(w), fit(h))
}

/// The refined alpha of `image`, 0..1 per pixel at full size.
fn matte_with(
    net: &BiRefNet,
    image: &DynamicImage,
    progress: &dyn Fn(f32),
    cancel: &AtomicBool,
) -> io::Result<Vec<f32>> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let rgb = image.to_rgb8();
    let (iw, ih) = input_size(w, h);
    let small = imageops::resize(&rgb, iw as u32, ih as u32, Resample::Triangle);
    let input = Map {
        c: 3,
        h: ih,
        w: iw,
        data: matte::normalize(small.as_raw()),
    };
    let mask = matte::sigmoid(&net.forward(&input, cancel, progress)?);
    check(cancel)?;
    let (gw, gh) = guide_size(w, h);
    let guide = imageops::resize(&rgb, gw as u32, gh as u32, Resample::Triangle);
    let coeffs = matte::colour_guide(
        &planes(&guide),
        &matte::upscale(&mask, iw, ih, gw, gh),
        gw,
        gh,
        // About four of the network's pixels: its mask is soft over one or two.
        (4.0 * gw.max(gh) as f32 / iw.max(ih) as f32).ceil() as usize,
        1e-4,
    );
    check(cancel)?;
    let coeffs = coeffs.map(|c| matte::upscale(&c, gw, gh, w, h));
    let mut alpha = matte::apply_guide(&coeffs, &planes(&rgb));
    matte::tidy(&mut alpha);
    Ok(alpha)
}

/// The size the guided filter works at for an image of `w × h`.
fn guide_size(w: usize, h: usize) -> (usize, usize) {
    let scale = (GUIDE_SIDE as f32 / w.max(h) as f32).min(1.0);
    let fit = |v: usize| ((v as f32 * scale).round() as usize).max(1);
    (fit(w), fit(h))
}

/// An RGB image as three planes, 0..1.
fn planes(rgb: &image::RgbImage) -> [Vec<f32>; 3] {
    [0, 1, 2].map(|c| rgb.pixels().map(|p| p.0[c] as f32 / 255.0).collect())
}

/// The refined alpha of `image` with the model kept loaded, 0..1 per pixel at full size.
fn matte(
    image: &DynamicImage,
    progress: &dyn Fn(f32),
    cancel: &AtomicBool,
) -> io::Result<Vec<f32>> {
    let mut net = NET.lock().unwrap_or_else(|e| e.into_inner());
    let loaded = match net.take() {
        Some(loaded) => loaded,
        None => load()?,
    };
    let loaded = net.insert(loaded);
    check(cancel)?;
    progress(0.05);
    let alpha = matte_with(loaded, image, &|f| progress(0.05 + f * 0.85), cancel);
    if HOLDS.load(Ordering::SeqCst) == 0 {
        net.take();
    }
    progress(0.95);
    alpha
}

/// The subject's own colour per plane, so edges don't carry a rim of the old background.
fn foreground(rgba: &RgbaImage, alpha: &[f32], cancel: &AtomicBool) -> io::Result<[Vec<u8>; 3]> {
    let (w, h) = (rgba.width() as usize, rgba.height() as usize);
    let scale = (w.max(h) as f32 / 1024.0).max(1.0);
    let mut planes: [Vec<u8>; 3] = Default::default();
    for (c, plane) in planes.iter_mut().enumerate() {
        let src: Vec<f32> = rgba.pixels().map(|p| p.0[c] as f32 / 255.0).collect();
        *plane = matte::foreground(&src, alpha, w, h, scale)
            .iter()
            .map(|v| (v * 255.0).round() as u8)
            .collect();
        check(cancel)?;
    }
    Ok(planes)
}

#[cfg(test)]
mod tests;
