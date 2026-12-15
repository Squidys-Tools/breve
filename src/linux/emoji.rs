//! Colour emoji as pictures, drawn from Noto Color Emoji with swash. GPUI's text on Linux falls
//! back to the first font that has a glyph, and DejaVu Sans, installed nearly everywhere, comes
//! before the emoji font with outline faces of its own; and GPUI refuses a font without Latin
//! letters as a text's own family. So the emoji picker draws each emoji as an image instead.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use gpui::RenderImage;
use image::{Frame, RgbaImage};
use swash::FontRef;
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::shape::ShapeContext;
use swash::zeno::Format;

const FILE: &str = "NotoColorEmoji";

type Drawn = HashMap<(String, u32), Option<Arc<RenderImage>>>;

static FONT: OnceLock<Option<Vec<u8>>> = OnceLock::new();
static DRAWN: Mutex<Option<Drawn>> = Mutex::new(None);

/// `glyph` drawn `side` pixels square, kept for the next ask; None without the font, or for a
/// sequence the font draws as more than one glyph.
pub fn image(glyph: &str, side: u32) -> Option<Arc<RenderImage>> {
    let mut drawn = DRAWN.lock().unwrap_or_else(|err| err.into_inner());
    let drawn = drawn.get_or_insert_default();
    let key = (glyph.to_owned(), side);
    if let Some(image) = drawn.get(&key) {
        return image.clone();
    }
    let image = FONT
        .get_or_init(load)
        .as_deref()
        .and_then(|font| draw(font, glyph, side));
    drawn.insert(key, image.clone());
    image
}

fn draw(font: &[u8], glyph: &str, side: u32) -> Option<Arc<RenderImage>> {
    let font = FontRef::from_index(font, 0)?;
    // The font joins a keycap only without its U+FE0F, which swash keeps as a missing glyph.
    let id = shaped(font, glyph).or_else(|| shaped(font, &glyph.replace('\u{fe0f}', "")))?;
    let mut context = ScaleContext::new();
    let mut scaler = context.builder(font).size(side as f32).build();
    let image = Render::new(&[
        Source::ColorBitmap(StrikeWith::BestFit),
        Source::ColorOutline(0),
    ])
    .format(Format::Alpha)
    .render(&mut scaler, id)?;
    let (width, height) = (image.placement.width, image.placement.height);
    // GPUI's images are BGRA.
    let mut pixels = image.data;
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let frame = Frame::new(RgbaImage::from_raw(width, height, pixels)?);
    Some(Arc::new(RenderImage::new(vec![frame])))
}

/// The one glyph the font draws `text` as, if it is one.
fn shaped(font: FontRef, text: &str) -> Option<u16> {
    let mut ids = Vec::new();
    let mut shaping = ShapeContext::new();
    let mut shaper = shaping.builder(font).build();
    shaper.add_str(text);
    shaper.shape_with(|cluster| ids.extend(cluster.glyphs.iter().map(|glyph| glyph.id)));
    match ids[..] {
        [id] if id != 0 => Some(id),
        _ => None,
    }
}

/// The font's file, from the folders fontconfig reads by default.
fn load() -> Option<Vec<u8>> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|home| home.join(".local/share")));
    let data_dirs =
        std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    let folders = (data_home.into_iter())
        .chain(data_dirs.split(':').map(PathBuf::from))
        .map(|dir| dir.join("fonts"))
        .chain(home.map(|home| home.join(".fonts")));
    for folder in folders {
        if let Some(file) = find(&folder, 4) {
            return std::fs::read(&file)
                .inspect_err(|err| eprintln!("breve: could not read {}: {err}", file.display()))
                .ok();
        }
    }
    eprintln!("breve: no Noto Color Emoji: the emoji picker draws emoji as text");
    None
}

fn find(folder: &Path, depth: usize) -> Option<PathBuf> {
    let entries = std::fs::read_dir(folder).ok()?;
    let mut folders = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(FILE) && name.ends_with(".ttf") {
            return Some(path);
        }
        if depth > 0 && path.is_dir() {
            folders.push(path);
        }
    }
    folders
        .into_iter()
        .find_map(|folder| find(&folder, depth - 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::emoji::{Catalog, Tone};

    #[test]
    #[ignore = "needs Noto Color Emoji installed"]
    fn every_offered_emoji_draws_in_colour_in_every_tone() {
        let mut missing = Vec::new();
        for tone in Tone::ALL {
            let catalog = Catalog::new(tone);
            for at in 0.. {
                let Some(emoji) = catalog.get(at) else {
                    break;
                };
                if image(emoji.glyph, 32).is_none() {
                    missing.push(emoji.glyph);
                }
            }
        }
        assert!(missing.is_empty(), "drawn as text: {missing:?}");
    }
}
