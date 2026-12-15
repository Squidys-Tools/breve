//! Colour emoji as pictures: none on Windows, where DirectWrite draws them in colour as text.

use std::sync::Arc;

use gpui::RenderImage;

pub fn image(_glyph: &str, _side: u32) -> Option<Arc<RenderImage>> {
    None
}
