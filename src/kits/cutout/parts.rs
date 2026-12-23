//! The small pieces of Cutout's stage: its notes, swatches and buttons.

use gpui::{Context, Div, FontWeight, MouseButton, Stateful, div, prelude::*, px, rgb, rgba};

use crate::icons::{Icon, icon};
use crate::kits::keep_press;
use crate::{Island, sheen};
use model::cutout::Backdrop;

const SWATCH: f32 = 30.0;

/// A line in the middle of the picture's place, with a bar under it while `progress` runs.
pub(super) fn note(text: impl Into<gpui::SharedString>, progress: Option<f32>) -> Div {
    let mut note = div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .px(px(40.0))
        .child(icon(Icon::RemoveBackground, 28.0, rgba(0xffffff8c)))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(rgba(0xffffffb3))
                .text_center()
                .child(text.into()),
        );
    if let Some(f) = progress {
        note = note.child(
            div()
                .w(px(160.0))
                .h(px(4.0))
                .rounded_full()
                .bg(rgba(0xffffff1f))
                .child(
                    div()
                        .h_full()
                        .w(px(160.0 * f.clamp(0.0, 1.0)))
                        .rounded_full()
                        .bg(rgba(0xffffffd9)),
                ),
        );
    }
    note
}

/// What a backdrop looks like in its swatch.
pub(super) fn swatch(backdrop: Backdrop) -> Stateful<Div> {
    let base = div()
        .id(backdrop.label())
        .size(px(SWATCH))
        .rounded_full()
        .overflow_hidden()
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center();
    match backdrop {
        Backdrop::Clear => base.bg(rgb(0x484848)).child(
            // Two grey quarters read as a checkerboard at this size.
            div().size_full().flex().flex_wrap().children(
                [0x343434, 0x5a5a5a, 0x5a5a5a, 0x343434].map(|c| {
                    div()
                        .w(px(SWATCH / 2.0 - 2.0))
                        .h(px(SWATCH / 2.0 - 2.0))
                        .bg(rgb(c))
                }),
            ),
        ),
        Backdrop::White => base.bg(rgb(0xffffff)),
        Backdrop::Black => base.bg(rgb(0x000000)),
        Backdrop::Blur => base
            .bg(rgba(0x8aa0b8ff))
            .child(div().size(px(12.0)).rounded_full().bg(rgba(0xffffffb3))),
    }
}

pub(super) fn round_button(id: &'static str, glyph: Icon) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .size(px(26.0))
        .rounded_full()
        .bg(rgba(0x00000080))
        .hover(|button| button.bg(rgba(0x000000b3)))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .child(icon(glyph, 14.0, rgb(0xffffff)))
}

pub(super) fn button(
    id: &'static str,
    label: &'static str,
    glyph: Icon,
    enabled: bool,
    cx: &mut Context<Island>,
) -> Stateful<Div> {
    let colour = if enabled {
        rgba(0xffffffff)
    } else {
        rgba(0xffffff59)
    };
    div()
        .id(id)
        .flex_1()
        .h(px(32.0))
        .rounded(px(10.0))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .text_size(px(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colour)
        .when(enabled, |b| sheen::button(b.cursor_pointer()))
        .when(!enabled, sheen::unlit)
        .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
        .child(icon(glyph, 14.0, colour))
        .child(label)
}
