//! Writes `assets/app-icon/`: the app icon as real assets, one PNG and one Windows icon per
//! style (`model::app_icon::Style`). The build links the `.ico` files into the exe
//! (`build/res.rs`) and the app decodes a PNG where it draws the icon itself
//! (`src/app_icon.rs`); the drawing code in `crates/model/src/app_icon.rs` stays the source
//! they are made from, and this tool is how they are made again when it changes.
//!
//!   cargo run -p breve-icon-gen

use std::path::Path;
use std::process::ExitCode;

use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};
use model::app_icon::{Style, app_icon};

/// The sizes inside each Windows icon. Every image is PNG-compressed, which Windows has read
/// since Vista, far below what GPUI asks.
const SIZES: &[usize] = &[16, 20, 24, 32, 40, 48, 64, 256];
/// The standalone PNG's side, the icon's biggest size.
const SIDE: usize = 256;

fn main() -> ExitCode {
    match write_all() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}

fn write_all() -> Result<(), String> {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/app-icon");
    std::fs::create_dir_all(&out).map_err(|err| format!("{}: {err}", out.display()))?;
    for (style, name) in [
        (Style::Dark, "dark"),
        (Style::Light, "light"),
        (Style::Dev, "dev"),
    ] {
        let png = png_bytes(style, SIDE)?;
        write(&out.join(format!("{name}.png")), &png)?;
        let images = SIZES
            .iter()
            .map(|&side| png_bytes(style, side).map(|png| (side, png)))
            .collect::<Result<Vec<_>, _>>()?;
        write(&out.join(format!("{name}.ico")), &ico(&images))?;
        println!("wrote {name}.png and {name}.ico");
    }
    Ok(())
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|err| format!("{}: {err}", path.display()))
}

/// The style at `side`×`side` as a PNG. `app_icon` draws BGRA; a PNG is RGBA.
fn png_bytes(style: Style, side: usize) -> Result<Vec<u8>, String> {
    let mut rgba = app_icon(style, side);
    for [b, _, r, _] in rgba.as_chunks_mut::<4>().0 {
        std::mem::swap(b, r);
    }
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(&rgba, side as u32, side as u32, ExtendedColorType::Rgba8)
        .map_err(|err| format!("encode the {side}px png: {err}"))?;
    Ok(out)
}

/// One `.ico`: a header, a directory entry per image, then the images one after another.
fn ico(images: &[(usize, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![0, 0, 1, 0];
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = (6 + 16 * images.len()) as u32;
    for (side, png) in images {
        let side = if *side >= 256 { 0 } else { *side as u8 };
        out.extend_from_slice(&[side, side, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(png.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in images {
        out.extend_from_slice(png);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The directory points at whole PNGs, biggest last.
    #[test]
    fn the_ico_directory_reads_back() {
        let images: Vec<(usize, Vec<u8>)> = SIZES
            .iter()
            .map(|&side| (side, png_bytes(Style::Dark, side).unwrap()))
            .collect();
        let ico = ico(&images);
        assert_eq!(&ico[..4], &[0, 0, 1, 0]);
        let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
        assert_eq!(count, SIZES.len());
        for (i, &(side, ref png)) in images.iter().enumerate() {
            let entry = &ico[6 + 16 * i..6 + 16 * (i + 1)];
            let side_byte = if side >= 256 { 0 } else { side as u8 };
            assert_eq!(entry[0], side_byte, "{side}px width");
            assert_eq!(entry[1], side_byte, "{side}px height");
            let length = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
            let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
            assert_eq!(length, png.len(), "{side}px length");
            assert_eq!(
                &ico[offset..offset + 8],
                b"\x89PNG\r\n\x1a\n",
                "{side}px png"
            );
            assert_eq!(
                &ico[offset..offset + length],
                png.as_slice(),
                "{side}px bytes"
            );
        }
    }
}
