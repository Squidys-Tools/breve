//! What a chip looks like: its picture, springing in and out, over its name and its size.

use gpui::{Div, FontWeight, ObjectFit, div, hsla, img, prelude::*, px, rgb, rgba};

use super::{ACCENT, CHIP, FRAME, FRAME_TOP, ICON};
use crate::icons::{Icon, icon};
use crate::{Island, halo};
use model::ledge::Chip;

/// The share of its size the picture springs in from, and out to.
const FROM: f32 = 0.4;
/// It fades in between these shares of the way in, and out again: gone well before its spring's slow tail.
const FADE: (f32, f32) = (0.2, 0.8);

/// How a chip stands while the ledge is worked with.
pub(super) enum Pick {
    /// On its way out: nothing acts on it.
    Out,
    /// Not picking: it lights up under the pointer.
    Idle,
    /// Picking, with this one picked or not.
    Picking(bool),
}

/// While picking, the corner of every chip's picture: a ring, filled with a tick once picked.
fn check(picked: bool) -> Div {
    let badge = div()
        .absolute()
        .top(px(-3.0))
        .right(px(-3.0))
        .size(px(20.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .border_2();
    match picked {
        true => badge
            .bg(rgb(ACCENT))
            .border_color(rgb(0xffffff))
            .child(icon(Icon::Tick, 12.0, rgb(0xffffff))),
        false => badge.bg(rgba(0x00000080)).border_color(rgba(0xffffffb3)),
    }
}

/// How much of it shows as it springs in or out.
pub(super) fn solid(chip: &Chip) -> f32 {
    ((chip.grown() - FADE.0) / (FADE.1 - FADE.0)).clamp(0.0, 1.0)
}

impl Island {
    pub(super) fn pick(&self, index: usize) -> Pick {
        match self.ledge.is_picking() {
            true => Pick::Picking(self.ledge.is_selected(index)),
            false => Pick::Idle,
        }
    }

    /// A chip that has left the ledge, where it was.
    pub(in crate::island) fn leaving_chip(&self, chip: &Chip) -> Div {
        self.face(chip, Pick::Out)
            .left(px(chip.left() - self.pager.chips.along()))
    }

    pub(super) fn face(&self, chip: &Chip, pick: Pick) -> Div {
        let item = chip.item();
        let scale = FROM + (1.0 - FROM) * chip.grown().max(0.0);
        let picture = match self.icons.get(&item.path) {
            Some(icon) => img(icon.clone())
                .size(px(ICON * scale))
                .rounded(px(6.0 * scale))
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => div()
                .size(px((ICON - 8.0) * scale))
                .rounded(px(10.0 * scale))
                .bg(hsla(item.badge_hue(), 0.55, 0.45, 1.0))
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .child(item.badge_label())
                .into_any_element(),
        };
        let frame = div()
            .size(px(FRAME * scale))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(14.0 * scale))
            .child(picture);
        // Picked shows on the picture alone, an accent ring and a ticked badge, never a fill
        // behind the whole chip.
        let lit = |frame: Div| frame.group_hover("chip", |style| style.bg(rgba(0xffffff12)));
        let (frame, badge) = match pick {
            Pick::Out => (frame, None),
            Pick::Idle => (lit(frame), None),
            Pick::Picking(false) => (lit(frame), Some(check(false))),
            Pick::Picking(true) => (
                lit(frame)
                    .bg(rgba(ACCENT << 8 | 0x1f))
                    .border_2()
                    .border_color(rgb(ACCENT)),
                Some(check(true)),
            ),
        };
        div()
            .absolute()
            .top_0()
            .w(px(CHIP.0))
            .h(px(CHIP.1))
            .flex()
            .flex_col()
            .items_center()
            .pt(px(FRAME_TOP))
            .opacity(self.pager.chips.seen(chip.left()) * solid(chip))
            // The badge after the frame, so it is drawn over the frame's ring.
            .child(
                div()
                    .relative()
                    .size(px(FRAME))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(frame)
                    .children(badge),
            )
            .child(
                div()
                    .mt(px(4.0))
                    .w(px(CHIP.0))
                    .flex()
                    .flex_col_reverse()
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .text_size(px(11.0))
                            .line_height(px(14.0))
                            .child(halo::line(item.detail())),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_center()
                            .truncate()
                            .child(item.name()),
                    ),
            )
    }
}
