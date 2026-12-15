//! The dark card the stats kits are drawn on: its colours, its small caps labels, and a painter
//! that mixes solid fills with a checkerboard of two-pixel cells, which reads as a dithered shade
//! without a gradient or an image. Edges and cells snap to device pixels so the dither stays
//! crisp at any scale.

use gpui::{Bounds, Div, FontWeight, Hsla, Window, div, fill, point, prelude::*, px, rgba, size};

pub(super) const PANEL: u32 = 0x0e0e0ee6;
pub(super) const TEXT: u32 = 0xf3f3f3ff;
pub(super) const DIM: u32 = 0x8b8b8bff;
pub(super) const FAINT: u32 = 0x5c5c5cff;
/// Running low or nearly full, then out or full.
pub(super) const AMBER: u32 = 0xf4c15d;
pub(super) const RED: u32 = 0xef6b5b;

/// An `0xRRGGBB` colour at full strength.
pub(super) fn opaque(hex: u32) -> u32 {
    hex << 8 | 0xff
}

pub(super) fn tint(colour: u32, alpha: u8) -> Hsla {
    rgba(colour << 8 | u32::from(alpha)).into()
}

/// The panel itself, padded, its children in a column.
pub(super) fn panel() -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .px(px(9.0))
        .py(px(7.0))
        .rounded(px(12.0))
        .bg(rgba(PANEL))
        .text_color(rgba(TEXT))
}

pub(super) fn label(text: impl Into<gpui::SharedString>) -> Div {
    div()
        .text_size(px(9.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgba(DIM))
        .whitespace_nowrap()
        .child(text.into())
}

/// Logical pixels on the device's grid.
#[derive(Clone, Copy)]
pub(super) struct Grid {
    scale: f32,
}

impl Grid {
    pub(super) fn new(window: &Window) -> Self {
        Grid {
            scale: window.scale_factor(),
        }
    }

    fn snap(self, logical: f32) -> f32 {
        (logical * self.scale).round() / self.scale
    }

    /// One cell of the checkerboard: two device pixels, or more on a dense screen.
    fn cell(self) -> f32 {
        (2.0 * self.scale).round().max(2.0) / self.scale
    }

    pub(super) fn rect(
        self,
        window: &mut Window,
        (left, right): (f32, f32),
        (top, bottom): (f32, f32),
        colour: Hsla,
    ) {
        let (left, right, top, bottom) = (
            self.snap(left),
            self.snap(right),
            self.snap(top),
            self.snap(bottom),
        );
        if right > left && bottom > top {
            let bounds = Bounds::new(
                point(px(left), px(top)),
                size(px(right - left), px(bottom - top)),
            );
            window.paint_quad(fill(bounds, colour));
        }
    }

    /// Every other cell of a rectangle, counted from its bottom left so rectangles stacked on
    /// one another share one pattern.
    pub(super) fn checker(
        self,
        window: &mut Window,
        (left, right): (f32, f32),
        (top, bottom): (f32, f32),
        colour: Hsla,
    ) {
        let cell = self.cell();
        let (left, right, top, bottom) = (
            self.snap(left),
            self.snap(right),
            self.snap(top),
            self.snap(bottom),
        );
        let mut row = 0;
        let mut y = bottom;
        while y > top + 0.01 {
            let cell_top = (y - cell).max(top);
            let mut x = left + if row % 2 == 0 { 0.0 } else { cell };
            while x < right - 0.01 {
                self.rect(window, (x, (x + cell).min(right)), (cell_top, y), colour);
                x += 2.0 * cell;
            }
            y = cell_top;
            row += 1;
        }
    }
}
