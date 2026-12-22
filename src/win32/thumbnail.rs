//! The shell's own picture of a file, as Explorer shows it: a thumbnail where the file has one
//! (photos, videos, documents with previews), its icon otherwise. Wants COM on the calling
//! thread ([`super::with_mta`]).

use std::ffi::c_void;
use std::path::Path;

use image::RgbaImage;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, GetObjectW, HBITMAP,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF, SIIGBF_BIGGERSIZEOK,
    SIIGBF_ICONONLY, SIIGBF_THUMBNAILONLY,
};
use windows::core::HSTRING;

use crate::log::LogErr;

/// `path`'s picture about `size` physical pixels square, as BGRA with straight alpha.
pub fn file(path: &Path, size: i32) -> Option<RgbaImage> {
    shell_pixels(&HSTRING::from(path.as_os_str()), size, SIIGBF_BIGGERSIZEOK)
}

/// The file's own picture, or None where it would be the icon of its kind.
pub fn picture(path: &Path, size: i32) -> Option<RgbaImage> {
    let flags = SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK;
    shell_pixels(&HSTRING::from(path.as_os_str()), size, flags)
}

/// The same for files whose [`icon`]s are: a program, a shortcut or a folder may have one of its
/// own, so each file has its.
pub fn icon_key(path: &Path, _is_folder: bool) -> String {
    path.to_string_lossy().into_owned()
}

/// The file's icon, as Explorer's lists show it.
pub fn icon(path: &Path, _is_folder: bool, size: i32) -> Option<RgbaImage> {
    shell_pixels(
        &HSTRING::from(path.as_os_str()),
        size,
        SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
    )
}

/// The icon for a parsing name (an AppsFolder id among them), as [`file`] gives it.
pub fn parsing_name(parsing_name: &str, size: i32) -> Option<RgbaImage> {
    let parsing_name = HSTRING::from(parsing_name);
    shell_pixels(&parsing_name, size, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)
}

fn shell_pixels(parsing_name: &HSTRING, size: i32, flags: SIIGBF) -> Option<RgbaImage> {
    let (width, height, mut pixels) = unsafe { shell_bitmap(parsing_name, size, flags) }?;
    straighten(&mut pixels);
    // GPUI's images are BGRA with straight alpha, whatever the buffer's type says.
    RgbaImage::from_raw(width, height, pixels)
}

unsafe fn shell_bitmap(
    parsing_name: &HSTRING,
    size: i32,
    flags: SIIGBF,
) -> Option<(u32, u32, Vec<u8>)> {
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(parsing_name, None) }.ok()?;
    let bitmap = unsafe { factory.GetImage(SIZE { cx: size, cy: size }, flags) }.ok()?;
    let pixels = unsafe { bitmap_pixels(bitmap) };
    unsafe { DeleteObject(bitmap.into()) }.ok().log_err();
    pixels
}

/// The bitmap's pixels as top-down 32-bit BGRA.
unsafe fn bitmap_pixels(bitmap: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    let mut info = BITMAP::default();
    let got = unsafe {
        GetObjectW(
            bitmap.into(),
            size_of::<BITMAP>() as i32,
            Some(&mut info as *mut BITMAP as *mut c_void),
        )
    };
    let (width, height) = (info.bmWidth, info.bmHeight.abs());
    if got == 0 || width <= 0 || height <= 0 {
        return None;
    }
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Negative: rows top to bottom.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let dc = unsafe { CreateCompatibleDC(None) };
    let lines = unsafe {
        GetDIBits(
            dc,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr() as *mut c_void),
            &mut header,
            DIB_RGB_COLORS,
        )
    };
    unsafe { DeleteDC(dc) }.ok().log_err();
    (lines == height).then_some((width as u32, height as u32, pixels))
}

/// The shell hands back premultiplied alpha for icons, and no alpha at all (every byte 0) for
/// most photo and video thumbnails; GPUI wants straight alpha.
fn straighten(bgra: &mut [u8]) {
    if bgra.as_chunks::<4>().0.iter().all(|px| px[3] == 0) {
        bgra.as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|px| px[3] = 255);
        return;
    }
    for px in bgra.as_chunks_mut::<4>().0 {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut px[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thumbnail_without_alpha_becomes_opaque() {
        let mut px = vec![10, 20, 30, 0, 40, 50, 60, 0];
        straighten(&mut px);
        assert_eq!(px, [10, 20, 30, 255, 40, 50, 60, 255]);
    }

    #[test]
    fn premultiplied_icon_pixels_are_straightened() {
        // Half-transparent white, premultiplied; a clear pixel; an opaque one.
        let mut px = vec![128, 128, 128, 128, 0, 0, 0, 0, 1, 2, 3, 255];
        straighten(&mut px);
        assert_eq!(px, [255, 255, 255, 128, 0, 0, 0, 0, 1, 2, 3, 255]);
    }
}
