//! What the panel draws over its glass for each card: the chosen card's highlight, a minimized window's
//! stand-in picture, the title row, and the scrollbar.

use gpui::{AnyElement, Div, FontWeight, Pixels, div, img, prelude::*, px, rgba};

use super::{FACE, HIGHLIGHT_RADIUS, HIGHLIGHT_REACH, STAND_IN, TEXT, View};
use crate::switcher::shape::{Outline, THUMB_RADIUS};
use gpui_glass::glide::{Glide, Place};
use gpui_glass::look;
use model::float::Rect;
use model::switcher::{ROWS, fit};

impl View {
    pub(super) fn logical(&self, v: i32) -> Pixels {
        px(v as f32 / self.scale)
    }

    /// `rect` (physical pixels) in logical pixels.
    pub(super) fn logical_rect(&self, rect: Rect) -> Outline {
        let at = |v: i32| v as f32 / self.scale;
        Outline {
            left: at(rect.left),
            top: at(rect.top),
            right: at(rect.right),
            bottom: at(rect.bottom),
        }
    }

    /// Send the highlight to the chosen card.
    pub(super) fn follow_chosen(&mut self) {
        let slot = self.grid.chosen().and_then(|at| self.grid.slot(at));
        let Some((column, row)) = slot else {
            self.highlight = None;
            return;
        };
        let card = self.logical_rect(self.sizes.card(column, row));
        let place = Place {
            left: card.left - HIGHLIGHT_REACH,
            top: card.top - HIGHLIGHT_REACH,
            width: card.right - card.left + 2.0 * HIGHLIGHT_REACH,
            height: card.bottom - card.top + 2.0 * HIGHLIGHT_REACH,
        };
        self.highlight
            .get_or_insert_with(|| Glide::new(place))
            .to(place);
    }

    fn highlighted(&self) -> Option<Div> {
        let place = self.highlight.as_ref()?.place();
        Some(
            div()
                .absolute()
                .left(px(place.left))
                .top(px(place.top))
                .w(px(place.width))
                .h(px(place.height)),
        )
    }

    /// The highlight's faint fill, under the pictures.
    pub(super) fn face(&self) -> Option<Div> {
        Some((self.highlighted()?.rounded(px(HIGHLIGHT_RADIUS))).bg(rgba(FACE)))
    }

    /// The highlight's glass, over the pictures and titles it glides across.
    pub(super) fn lens(&self) -> Option<Div> {
        let glass = look().glass().corner_radius(px(HIGHLIGHT_RADIUS));
        Some(self.highlighted()?.child(glass))
    }

    /// The picture of a window that has no live one: the one kept of it, else its program's icon
    /// in the middle of the box.
    pub(super) fn stand_in(&self, at: usize, cell: Rect) -> Option<AnyElement> {
        let shown = &self.windows[at];
        if shown.live {
            return None;
        }
        if let Some((image, size)) = self.snaps.get(&shown.id) {
            let at = fit(*size, cell);
            return Some(
                img(image.clone())
                    .absolute()
                    .left(self.logical(at.left))
                    .top(self.logical(at.top))
                    .w(self.logical(at.right - at.left))
                    .h(self.logical(at.bottom - at.top))
                    .rounded(px(THUMB_RADIUS))
                    .into_any_element(),
            );
        }
        let image = (shown.exe.as_ref())
            .and_then(|exe| self.programs.get(exe))
            .and_then(|program| program.icon.clone());
        Some(
            div()
                .absolute()
                .left(self.logical(cell.left))
                .top(self.logical(cell.top))
                .w(self.logical(cell.right - cell.left))
                .h(self.logical(cell.bottom - cell.top))
                .flex()
                .items_center()
                .justify_center()
                .children(image.map(|image| img(image).size(px(48.0))))
                .into_any_element(),
        )
    }

    /// The row under a card: its program's icon and its title.
    pub(super) fn label(&self, at: usize, cell: Rect) -> AnyElement {
        let shown = &self.windows[at];
        let program = shown.exe.as_ref().and_then(|exe| self.programs.get(exe));
        let side = px(16.0);
        let picture = match program.and_then(|program| program.icon.clone()) {
            Some(image) => img(image).size(side).into_any_element(),
            None => div()
                .size(side)
                .rounded(px(4.0))
                .bg(rgba(STAND_IN))
                .into_any_element(),
        };
        let text = div()
            .flex_1()
            .min_w_0()
            .line_clamp(1)
            .text_ellipsis()
            .text_size(px(13.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgba(TEXT))
            .child(shown.title.clone());
        div()
            .absolute()
            .left(self.logical(cell.left))
            .top(self.logical(cell.bottom))
            .w(self.logical(cell.right - cell.left))
            .h(self.logical(self.sizes.label))
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(2.0))
            .child(picture)
            .child(text)
            .into_any_element()
    }

    /// A thin bar at the right edge saying how far down the grid the view is.
    pub(super) fn scrollbar(&self, height: i32) -> Option<AnyElement> {
        let rows = self.grid.rows();
        if rows <= ROWS {
            return None;
        }
        let track = height - 2 * self.sizes.pad;
        let length = track * ROWS as i32 / rows as i32;
        let top = self.sizes.pad + track * self.grid.top() as i32 / rows as i32;
        Some(
            div()
                .absolute()
                .right(px(7.0))
                .top(self.logical(top))
                .w(px(4.0))
                .h(self.logical(length))
                .rounded_full()
                .bg(rgba(0xffffff59))
                .into_any_element(),
        )
    }
}
