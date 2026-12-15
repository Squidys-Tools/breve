//! Which of the exe's icons shows (`model::icon_choice`), kept in step everywhere the app puts
//! one: the tray icon, the Start shortcut and Installed apps, and Send to. Explorer shows the
//! exe file itself with its first icon whatever is chosen. On Auto, the tray thread calls
//! [`show`] again when the taskbar's theme changes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use gpui::RenderImage;
use image::{Frame, RgbaImage, imageops::FilterType};
use model::app_icon::Style;
use model::icon_choice::Choice;

use crate::autostart::RegString;
use crate::os::{light_taskbar, sendto};
use crate::{install, tray, update};

type CachedIcons = Mutex<HashMap<(u16, u32), Arc<RenderImage>>>;

const CHOICE: RegString<'static> = RegString::new(r"Software\breve", "Icon");

pub fn choice() -> Choice {
    Choice::parse(CHOICE.value().as_deref())
}

pub fn set_choice(choice: Choice) -> crate::os::Result<()> {
    match choice.saved() {
        Some(saved) => CHOICE.set(saved)?,
        None => CHOICE.remove()?,
    }
    show();
    Ok(())
}

/// The icon resource to show now.
pub fn resource() -> u16 {
    choice().resource(update::STAMP.is_some(), light_taskbar())
}

/// The chosen icon as GPUI pixels, `side` physical pixels square.
pub fn render_image(side: u32) -> Option<Arc<RenderImage>> {
    static IMAGES: OnceLock<CachedIcons> = OnceLock::new();
    let choice = choice();
    let light_taskbar = light_taskbar();
    let resource = choice.resource(update::STAMP.is_some(), light_taskbar);
    let key = (resource, side);
    let cache = IMAGES.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(image) = cache.lock().ok()?.get(&key) {
        return Some(Arc::clone(image));
    }
    let style = choice.style(update::STAMP.is_some(), light_taskbar);
    let image = Arc::new(RenderImage::new(vec![Frame::new(pixels(style, side)?)]));
    cache.lock().ok()?.insert(key, Arc::clone(&image));
    Some(image)
}

/// The chosen icon, `side` pixels square, straight RGBA.
#[cfg_attr(
    windows,
    expect(
        dead_code,
        reason = "the Windows tray icon shows the exe's own resource"
    )
)]
pub(crate) fn rgba(side: u32) -> Option<RgbaImage> {
    let style = choice().style(update::STAMP.is_some(), light_taskbar());
    Some(resize(&decoded(style)?, side))
}

/// The style's icon `side` pixels square, in GPUI's byte order.
fn pixels(style: Style, side: u32) -> Option<RgbaImage> {
    let mut frame = resize(&decoded(style)?, side);
    // GPUI's images are BGRA.
    for pixel in frame.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(frame)
}

/// The style's PNG, committed in `assets/app-icon` (`crates/icon-gen` writes it), decoded.
fn decoded(style: Style) -> Option<RgbaImage> {
    let png: &[u8] = match style {
        Style::Dark => include_bytes!("../assets/app-icon/dark.png"),
        Style::Light => include_bytes!("../assets/app-icon/light.png"),
        Style::Dev => include_bytes!("../assets/app-icon/dev.png"),
    };
    Some(image::load_from_memory(png).ok()?.into_rgba8())
}

/// The decoded icon `side` pixels square. Resizing straight alpha bleeds the clear pixels'
/// black into the edge, so the colour channels are premultiplied while it scales.
fn resize(decoded: &RgbaImage, side: u32) -> RgbaImage {
    if decoded.width() == side {
        return decoded.clone();
    }
    let mut premultiplied = decoded.clone();
    for pixel in premultiplied.pixels_mut() {
        let alpha = pixel.0[3] as u32;
        for channel in pixel.0.iter_mut().take(3) {
            *channel = ((*channel as u32 * alpha + 127) / 255) as u8;
        }
    }
    let mut resized = image::imageops::resize(&premultiplied, side, side, FilterType::Lanczos3);
    for pixel in resized.pixels_mut() {
        let alpha = pixel.0[3] as u32;
        if alpha != 0 && alpha != 255 {
            for channel in pixel.0.iter_mut().take(3) {
                *channel = ((*channel as u32 * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
    resized
}

/// Show the icon now chosen everywhere.
pub fn show() {
    let icon = resource();
    tray::set_icon(icon);
    if let Ok(exe) = std::env::current_exe() {
        install::show_icon(&exe, icon);
        sendto::show_icon(&exe, icon);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The frame's bytes at a fraction of the way across and down. The frame is BGRA (GPUI's
    /// order), so the first byte is the colour's blue, the third its red.
    fn at(frame: &RgbaImage, fx: f32, fy: f32) -> [u8; 4] {
        let (width, height) = frame.dimensions();
        let (x, y) = ((fx * width as f32) as u32, (fy * height as f32) as u32);
        frame.get_pixel(x, y).0
    }

    #[test]
    fn the_frame_is_bgra_and_keeps_the_icons_shape_at_every_size() {
        for side in [16, 32, 96] {
            let frame = pixels(Style::Dev, side).expect("the dev png decodes");
            assert_eq!(frame.dimensions(), (side, side));
            assert_eq!(at(&frame, 0.0, 0.0)[3], 0, "{side}: clear in the corner");
            // The middle of the tile, as far from its edges as it gets: fully opaque even
            // after the downscale.
            let tile = at(&frame, 0.5, 0.5);
            assert_eq!(tile[3], 255, "{side}: the tile is opaque");
            // The dev tile is blue: in GPUI's byte order that is a high first byte and a low
            // third. A lost or doubled swap reads as red instead.
            assert!(
                tile[0] > 150 && tile[0] > tile[2] + 80,
                "{side}: a blue tile in GPUI's order, {tile:?}"
            );
        }
    }
}
