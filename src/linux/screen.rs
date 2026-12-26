//! Reading the screen, once, for Magnify and Copy text, and hiding the pointer over it. The screen
//! is read the way the lens does (`gpui_glass::capture`), which an X server, the wlroots-style
//! compositors and KDE's allow. GNOME's leaves it to the Screenshot portal, which may ask the user:
//! [`read_all`] waits for that, on a thread of its own, and [`read`] answers that it can't.

use std::fs;
use std::io;

use crate::glass::desktop;
use gpui_glass::capture;
use image::{RgbaImage, imageops};
use model::float::Rect;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

use super::shortcuts::{DESTINATION, PATH, request};
use crate::log::{LogErr, MissingOk, log};

/// The pixels of `area` (physical screen pixels), as top-down BGRA rows, and their width and
/// height.
pub fn read(area: Rect) -> io::Result<(u32, u32, Vec<u8>)> {
    let backend = capture::detect().map_err(io::Error::other)?;
    let image = capture::read(backend, desktop(area)).map_err(io::Error::other)?;
    Ok((image.width, image.height, image.bgra))
}

/// [`read`] for each of `areas`, the whole of every display. Blocking, for as long as the desktop
/// asks the user: call it from a worker thread.
pub fn read_all(areas: &[Rect]) -> io::Result<Vec<(u32, u32, Vec<u8>)>> {
    let direct: io::Result<Vec<_>> = areas.iter().map(|area| read(*area)).collect();
    direct.or_else(|err| {
        log(&format!("asking the portal for the screen: {err}"));
        portal(areas).map_err(io::Error::other)
    })
}

/// The desktop as the portal pictures it, all displays in one file, cut up into `areas`.
fn portal(areas: &[Rect]) -> Result<Vec<(u32, u32, Vec<u8>)>, String> {
    let connection = Connection::session().map_err(|why| why.to_string())?;
    let interface = "org.freedesktop.portal.Screenshot";
    let portal =
        Proxy::new(&connection, DESTINATION, PATH, interface).map_err(|why| why.to_string())?;
    let answer = request(&connection, "breve_screenshot", |mut options| {
        options.insert("interactive", Value::from(false));
        portal.call_method("Screenshot", &("", options))
    })?;
    let file = (answer.get("uri"))
        .and_then(|uri| String::try_from(uri.clone()).ok())
        .and_then(|uri| super::file_path(&uri))
        .ok_or("no picture in the portal's answer")?;
    let picture = image::open(&file).map_err(|why| why.to_string());
    // Made for this request alone; GNOME leaves it among the user's pictures.
    fs::remove_file(&file).missing_ok().log_err();
    Ok(cut(&picture?.into_rgba8(), areas))
}

/// Each of `areas` out of a picture of them all, whose pixels may be another size than theirs, as
/// B, G, R, A.
fn cut(picture: &RgbaImage, areas: &[Rect]) -> Vec<(u32, u32, Vec<u8>)> {
    let least = |side: fn(&Rect) -> i32| areas.iter().map(side).min().unwrap_or(0);
    let most = |side: fn(&Rect) -> i32| areas.iter().map(side).max().unwrap_or(0);
    let (left, top) = (least(|area| area.left), least(|area| area.top));
    let across = (most(|area| area.right) - left).max(1) as f32;
    let down = (most(|area| area.bottom) - top).max(1) as f32;
    let (width, height) = (picture.width() as f32, picture.height() as f32);
    let x = |at: i32| ((at - left) as f32 / across * width).round() as u32;
    let y = |at: i32| ((at - top) as f32 / down * height).round() as u32;
    (areas.iter())
        .map(|area| {
            let (from, to) = ((x(area.left), y(area.top)), (x(area.right), y(area.bottom)));
            let part = imageops::crop_imm(picture, from.0, from.1, to.0 - from.0, to.1 - from.1);
            let mut part = part.to_image();
            for pixel in part.pixels_mut() {
                pixel.0.swap(0, 2);
            }
            (part.width(), part.height(), part.into_raw())
        })
        .collect()
}

/// Hide the pointer over breve's windows, or show it again: GPUI's platform, patched, does it
/// from the next time the pointer enters one of them.
pub fn hide_pointer(hidden: bool) {
    gpui_platform_linux::hide_pointer(hidden);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_picture_is_cut_into_its_displays_at_its_own_scale() {
        let area = |left, right| Rect {
            left,
            top: 0,
            right,
            bottom: 10,
        };
        // Two displays side by side, the left one starting at -20, pictured at twice the size.
        let picture = RgbaImage::from_fn(80, 20, |x, _| match x < 40 {
            true => image::Rgba([1, 2, 3, 255]),
            false => image::Rgba([7, 8, 9, 255]),
        });
        let cut = cut(&picture, &[area(0, 20), area(-20, 0)]);
        assert_eq!((cut[0].0, cut[0].1), (40, 20));
        assert_eq!(cut[0].2[..4], [9, 8, 7, 255]);
        assert_eq!((cut[1].0, cut[1].1), (40, 20));
        assert_eq!(cut[1].2[156..160], [3, 2, 1, 255]);
    }
}
