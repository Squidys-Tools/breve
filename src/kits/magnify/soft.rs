//! The magnifier's other edge (`BREVE_MAGNIFY=soft`): a squeeze and a soft haze after Droppy's in
//! place of GPUI's glass, drawn on the CPU from the pixels of the screen each time it moves.

use std::sync::Arc;

use gpui::{App, Img, ObjectFit, Pixels, Point, RenderImage, img, prelude::*, px};
use image::{Frame, RgbaImage};

use model::magnify::soft::{Screen, margin, render};

pub(super) struct Soft {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub drawn: Option<Arc<RenderImage>>,
}

impl Soft {
    /// The glass `across` logical pixels wide with its middle `at`, `zoom` times.
    pub(super) fn glass(
        &mut self,
        at: Point<Pixels>,
        across: f32,
        zoom: f32,
        scale: f32,
        cx: &mut App,
    ) -> Option<Img> {
        let side = (across * scale).round().max(1.0) as u32;
        let full = side + 2 * margin(side);
        let screen = Screen {
            width: self.width,
            height: self.height,
            bgra: &self.pixels,
        };
        let center = (f32::from(at.x) * scale, f32::from(at.y) * scale);
        let buffer = RgbaImage::from_raw(full, full, render(&screen, center, zoom, side))?;
        let drawn = Arc::new(RenderImage::new(vec![Frame::new(buffer)]));
        if let Some(old) = self.drawn.replace(Arc::clone(&drawn)) {
            crate::icon::forget(vec![old], cx);
        }
        let across = full as f32 / scale;
        let glass = img(drawn)
            .absolute()
            .left(at.x - px(across / 2.0))
            .top(at.y - px(across / 2.0))
            .size(px(across))
            .object_fit(ObjectFit::Fill);
        Some(glass)
    }
}
