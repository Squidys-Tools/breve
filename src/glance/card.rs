//! The card a headset connecting opens with, after the iPhone's: its name on top, its picture
//! large in the middle with room to turn, and its batteries in a row under it, a ring for each
//! bud and the case when the earbuds report them.

use std::sync::Arc;

use gpui::{Div, FontWeight, RenderImage, canvas, div, img, prelude::*, px, rgb, rgba};

use super::view::{DIM, glyph};
use crate::hud::{GREEN, RED};
use crate::{icons, ring};
use model::headset::{Form, Power};

/// Taller than the open notch's 70 px threshold; the island tells the card from the open notch by its mode.
pub(super) const SIZE: (f32, f32) = (360.0, 316.0);
pub(super) const ART: f32 = 176.0;
const RING: (f32, f32) = (34.0, 3.5);
/// A battery at or below this is drawn red.
const LOW: u8 = 20;

/// What stands in the card's middle.
pub(super) enum Picture {
    /// The turntable's frame to show.
    Frame(Arc<RenderImage>),
    /// The turntable is being drawn: an empty space for a moment, not a glyph that pops.
    Drawing,
    /// The flat glyph, when the model doesn't draw.
    Glyph,
}

pub(super) fn card(name: &str, form: Form, power: Option<Power>, picture: Picture) -> Div {
    div()
        .w(px(SIZE.0))
        .h(px(SIZE.1))
        .flex_shrink_0()
        .px(px(20.0))
        .pt(px(18.0))
        .pb(px(16.0))
        .flex()
        .flex_col()
        .items_center()
        .justify_between()
        .child(
            div()
                .w_full()
                .text_center()
                .text_size(px(17.0))
                .font_weight(FontWeight::SEMIBOLD)
                .truncate()
                .child(name.to_owned()),
        )
        .child(
            div()
                .size(px(ART))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .children(match picture {
                    Picture::Frame(frame) => Some(img(frame).size(px(ART)).into_any_element()),
                    Picture::Drawing => None,
                    Picture::Glyph => {
                        Some(icons::icon(glyph(form), 72.0, rgb(0xffffff)).into_any_element())
                    }
                }),
        )
        .child(batteries(form, power))
}

/// A ring for each battery, or "Connected" under the picture when the headset reports none.
fn batteries(form: Form, power: Option<Power>) -> Div {
    let row = div()
        .h(px(RING.0 + 24.0))
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(30.0));
    match power {
        None => row.child(
            div()
                .text_size(px(13.0))
                .text_color(rgba(DIM))
                .child("Connected"),
        ),
        Some(Power::Single(percent)) => row.child(gauge(percent, Mark::Glyph(form))),
        Some(Power::Split { left, right, case }) => row.children(
            [(left, "L"), (right, "R"), (case, "Case")]
                .into_iter()
                .filter_map(|(percent, label)| Some(gauge(percent?, Mark::Label(label)))),
        ),
    }
}

/// What sits inside a ring: whose battery it is.
enum Mark {
    Glyph(Form),
    Label(&'static str),
}

/// A ring at `percent` with `mark` inside, and the percent under it.
fn gauge(percent: u8, mark: Mark) -> Div {
    let colour = if percent <= LOW { RED } else { GREEN };
    let fraction = f32::from(percent.min(100)) / 100.0;
    let inside = match mark {
        Mark::Glyph(form) => icons::icon(glyph(form), 16.0, rgb(colour)).into_any_element(),
        Mark::Label(label) => div()
            .text_size(px(if label.len() > 1 { 9.0 } else { 12.0 }))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(colour))
            .child(label)
            .into_any_element(),
    };
    let ring = div()
        .relative()
        .size(px(RING.0))
        .flex()
        .items_center()
        .justify_center()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| ring::paint(bounds, RING, fraction, colour, window),
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .child(inside);
    div()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(5.0))
        .child(ring)
        .child(div().text_size(px(15.0)).child(format!("{percent}%")))
}
