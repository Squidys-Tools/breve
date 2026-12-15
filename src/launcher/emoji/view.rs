//! Drawing the emoji page in the launcher's materials: the search field, the emoji in a grid
//! under their sections' headings, and a footer naming the selected one and what Enter does. As
//! the list does, it builds only the rows the scrolled viewport can show.

use gpui::{
    AnyElement, Context, Div, FontWeight, MouseMoveEvent, ObjectFit, SharedString, div, img,
    prelude::*, px, rgba,
};

use super::Picker;
use crate::clipboard::view::{DIM, TEXT};
use crate::icons::{Icon, icon};
use crate::launcher::palette::Palette;
use crate::launcher::view::{
    FOOTER, KEYCAP, LIST, MUTED, SECTION, SOFT, WIDTH, keycap, search_bar,
};
use crate::os;
use model::emoji::grid::Line;

pub(super) const COLUMNS: usize = 12;
pub(super) const CELL: f32 = 56.0;
pub(super) const HEADER: f32 = 30.0;
/// The grid's height above the footer.
pub(super) const GRID: f32 = LIST;
const GLYPH: f32 = 30.0;
/// The colour emoji font, for text: left to fallback, some come from a text font in outline.
const FONT: &str = if cfg!(windows) {
    "Segoe UI Emoji"
} else {
    "Noto Color Emoji"
};
/// Centres the columns in the launcher.
const INSET: f32 = (WIDTH - COLUMNS as f32 * CELL) / 2.0;

/// Its name as a label: CLDR names are lowercase.
fn title(name: &str) -> String {
    let mut chars = name.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

impl Palette {
    pub(in crate::launcher) fn emoji_page(&mut self, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let Some(picker) = self.emoji.as_ref() else {
            return [div().into_any_element(), div().into_any_element()];
        };
        let back = picker.back.then(|| {
            div()
                .id("emoji-back")
                .size(px(26.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.0))
                .bg(rgba(SOFT))
                .hover(|back| back.bg(rgba(KEYCAP)))
                .child(icon(Icon::ChevronLeft, 16.0, rgba(DIM)))
                .on_click(cx.listener(|this, _, _, cx| this.leave_emoji(cx)))
                .into_any_element()
        });
        let search = search_bar(&picker.query, "Search emoji\u{2026}", back);
        let grid = match picker.cells.is_empty() {
            true => empty(),
            false => self.emoji_grid(cx),
        };
        let body = div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(grid)
            .child(self.emoji_footer(cx))
            .into_any_element();
        [search.into_any_element(), body]
    }

    fn emoji_grid(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(picker) = self.emoji.as_ref() else {
            return empty();
        };
        let scroll_top = (-f32::from(picker.scroll.offset().y)).max(0.0);
        let mut children = vec![
            div()
                .absolute()
                .left(px(INSET + picker.cursor_x.value))
                .top(px(picker.cursor_y.value))
                .size(px(CELL))
                .rounded(px(12.0))
                .bg(rgba(SOFT))
                .into_any_element(),
        ];
        let shown = (picker.lines.iter()).filter(|(_, top)| {
            *top + CELL >= scroll_top - CELL && *top <= scroll_top + GRID + CELL
        });
        for &(line, top) in shown {
            match line {
                Line::Header { block } => {
                    let label = picker.blocks[block].section.label();
                    children.push(header(label, top));
                }
                Line::Row { first, end } => {
                    for cell in first..end {
                        children.push(self.emoji_cell(picker, cell, top, first, cx));
                    }
                }
            }
        }
        let height = picker.grid.height(HEADER, CELL);
        div()
            .id("emoji-grid")
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(px(GRID))
            .overflow_y_scroll()
            .track_scroll(&picker.scroll)
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(height.max(1.0)))
                    .children(children),
            )
            .into_any_element()
    }

    fn emoji_cell(
        &self,
        picker: &Picker,
        cell: usize,
        top: f32,
        first: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let glyph = picker.emoji(cell).map_or("", |emoji| emoji.glyph);
        let side = (GLYPH * self.scale).round() as u32;
        div()
            .id(("emoji", cell))
            .absolute()
            .left(px(INSET + (cell - first) as f32 * CELL))
            .top(px(top))
            .size(px(CELL))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(12.0))
            .child(drawn(glyph, GLYPH, side))
            .on_mouse_move(cx.listener(move |this, _: &MouseMoveEvent, _, cx| {
                this.hover_emoji(cell, cx);
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.choose_emoji(cell, false, window, cx);
            }))
            .into_any_element()
    }

    /// The selected emoji and its name, and what Enter and Ctrl+C do with it.
    fn emoji_footer(&self, cx: &mut Context<Self>) -> Div {
        let selected = self
            .emoji
            .as_ref()
            .and_then(|picker| picker.emoji(picker.selected))
            .copied();
        let named = selected.map(|emoji| {
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .min_w_0()
                .child(drawn(emoji.glyph, 22.0, (22.0 * self.scale).round() as u32))
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(rgba(DIM))
                        .line_clamp(1)
                        .text_ellipsis()
                        .child(SharedString::from(title(emoji.name))),
                )
        });
        let action = |id: &'static str, label: &'static str, keys: &[&'static str]| {
            div()
                .id(id)
                .h_full()
                .flex()
                .items_center()
                .gap(px(6.0))
                .pl(px(12.0))
                .pr(px(7.0))
                .rounded_full()
                .when(selected.is_none(), |action| action.opacity(0.4))
                .hover(|action| action.bg(rgba(KEYCAP)))
                .active(|action| action.opacity(0.75))
                .child(label)
                .children(keys.iter().map(|key| keycap(key)))
        };
        let primary = match super::TYPES {
            true => "Paste Emoji",
            false => "Copy Emoji",
        };
        let enter = action("emoji-enter", primary, &["\u{21b5}"])
            .font_weight(FontWeight::SEMIBOLD)
            .on_click(cx.listener(|this, _, window, cx| {
                let at = this.emoji.as_ref().map_or(0, |picker| picker.selected);
                this.choose_emoji(at, false, window, cx);
            }));
        let copy = super::TYPES.then(|| {
            action("emoji-copy", "Copy", &["Ctrl", "C"]).on_click(cx.listener(
                |this, _, window, cx| {
                    let at = this.emoji.as_ref().map_or(0, |picker| picker.selected);
                    this.choose_emoji(at, true, window, cx);
                },
            ))
        });
        let divider = copy
            .is_some()
            .then(|| div().w(px(1.0)).h(px(18.0)).bg(rgba(KEYCAP)));
        let pill = div()
            .h(px(32.0))
            .flex_none()
            .flex()
            .items_center()
            .rounded_full()
            .bg(rgba(SOFT))
            .text_size(px(13.0))
            .child(enter)
            .children(divider)
            .children(copy);
        div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(px(FOOTER))
            .flex()
            .items_center()
            .gap(px(12.0))
            .pl(px(20.0))
            .pr(px(12.0))
            .text_color(rgba(TEXT))
            .children(named)
            .child(div().flex_1())
            .child(pill)
    }
}

/// An emoji `size` pixels square: a picture where the system draws them as pictures (Linux),
/// else text in the colour emoji font.
fn drawn(glyph: &str, size: f32, side: u32) -> AnyElement {
    match os::emoji::image(glyph, side) {
        Some(image) => img(image)
            .size(px(size))
            .object_fit(ObjectFit::Contain)
            .into_any_element(),
        None => div()
            .font_family(FONT)
            .text_size(px(size))
            .line_height(px(size * 1.25))
            .child(SharedString::from(glyph.to_owned()))
            .into_any_element(),
    }
}

fn header(label: &'static str, top: f32) -> AnyElement {
    div()
        .absolute()
        .top(px(top))
        .left(px(INSET + 6.0))
        .h(px(HEADER))
        .flex()
        .items_end()
        .pb(px(4.0))
        .text_size(px(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgba(SECTION))
        .child(label)
        .into_any_element()
}

fn empty() -> AnyElement {
    div()
        .h(px(GRID))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(14.0))
        .text_color(rgba(MUTED))
        .child("No emoji found")
        .into_any_element()
}
