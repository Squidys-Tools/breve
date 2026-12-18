//! The Kits page, the open notch's third, after Droppy's: every kit that is on, as a tile in a
//! column of a strip. The page grows to fit four tiles, two columns of two; past that the strip
//! turns a whole page at a time, with a dot for each page. Turned to, the tiles come in one after
//! another. Edit (the capsule's Kits button, while the page
//! is up) lifts the cards' own controls off: a tile is then dragged to reorder, its badge takes it
//! off, the kits that are off wait as dashed tiles to be clicked on, and the last tile opens the
//! settings page's Kit Store.

use std::ops::Range;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, FontWeight, MouseButton, Rgba, ScrollEvent,
    Stateful, Window, div, prelude::*, px, rgb, rgba,
};

use super::{CARD, CATALOG, Card, Effect, FULL, State, keep_press};
use crate::icons::{Icon, icon};
use crate::{Island, config};
use model::kit_grid::{self, COLUMNS, GAP, entrance};

pub(super) const PAD: f32 = 10.0;
/// The room under the tiles for the page dots, while there is more than one page.
pub(super) const DOTS: f32 = 10.0;
/// The Kit Store tile's width, in columns.
const STORE_COLUMNS: usize = 3;
const RADIUS: f32 = 18.0;
/// The page with no tile on it.
const EMPTY: f32 = crate::frame::OPEN.1;
/// How far a tile rises as it comes in.
const RISE: f32 = 18.0;
/// A tile's fill and edge while editing, and a dashed one's fill under the pointer.
const TILE: u32 = 0xffffff0d;
const TILE_ALPHA: f32 = 0.05;
const EDGE_ALPHA: f32 = 0.08;
const DIM: u32 = 0xffffff80;
/// The badge that takes a tile off, at its fullest.
const BADGE: f32 = 20.0;

/// One tile: a kit's card, or, while editing, a kit that is off.
pub(super) struct Tile<'a> {
    id: &'static str,
    name: &'static str,
    card: &'a dyn Card,
    on: bool,
}

impl Tile<'_> {
    fn columns(&self) -> usize {
        kit_grid::span(self.card.width())
    }
}

/// Where the tiles go: the strip's columns of them, how many grid columns each takes, and the pages
/// of those columns.
pub(super) struct Layout {
    columns: Vec<Range<usize>>,
    widths: Vec<usize>,
    pub(super) pages: Vec<Range<usize>>,
}

/// A tile being dragged to a new place; it is its own preview.
#[derive(Clone, Copy)]
struct Moving {
    id: &'static str,
    name: &'static str,
    width: f32,
}

impl Render for Moving {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(self.width))
            .h(px(CARD))
            .rounded(px(RADIUS))
            .bg(rgba(0x2a2a2ee6))
            .border_1()
            .border_color(rgba(0xffffff59))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(0xffffff))
            .child(self.name)
    }
}

impl State {
    /// The tiles, left to right and down: the cards that are on in the lineup's order, then,
    /// while editing, those that are off in the catalog's.
    pub(super) fn tiles(&self) -> Vec<Tile<'_>> {
        let on = (self.lineup.ids().iter())
            .filter_map(|id| CATALOG.iter().position(|entry| entry.id == *id))
            .map(|at| (at, true));
        let off = (0..CATALOG.len())
            .filter(|at| self.editing && !self.lineup.contains(CATALOG[*at].id))
            .map(|at| (at, false));
        on.chain(off)
            .filter_map(|(at, on)| {
                let card = self.kits[at].card()?;
                let entry = &CATALOG[at];
                Some(Tile {
                    id: entry.id,
                    name: entry.name,
                    card,
                    on,
                })
            })
            .collect()
    }

    /// The columns each tile takes, the Kit Store's last while editing.
    fn spans(&self, tiles: &[Tile]) -> Vec<usize> {
        let store = self.editing.then_some(STORE_COLUMNS);
        tiles.iter().map(Tile::columns).chain(store).collect()
    }

    pub(super) fn layout(&self, tiles: &[Tile]) -> Layout {
        let spans = self.spans(tiles);
        let columns = kit_grid::columns(&spans, COLUMNS);
        let widths = kit_grid::column_spans(&spans, &columns);
        let pages = kit_grid::pages(&widths);
        Layout {
            columns,
            widths,
            pages,
        }
    }

    /// The page's size, padding included. With no tile it is as small as the plain open notch, and
    /// says so. Otherwise it is as wide as the strip's widest page and as tall as its tallest
    /// column, with room under it for the dots once there is more than one page.
    pub(crate) fn size(&self) -> (f32, f32) {
        let tiles = self.tiles();
        if tiles.is_empty() {
            return (0.0, EMPTY);
        }
        let layout = self.layout(&tiles);
        let wide = kit_grid::page_width(&layout.widths);
        let stack = (layout.columns.iter())
            .map(|column| column.len())
            .max()
            .unwrap_or(1) as f32;
        let tall = stack * CARD + (stack - 1.0) * GAP;
        let dots = if layout.pages.len() > 1 { DOTS } else { 0.0 };
        (wide + 2.0 * PAD, tall + 2.0 * PAD + dots)
    }

    /// The page. `visible`: it is on screen, so the cards' redraws are worth booking.
    pub(crate) fn page(&self, visible: bool, cx: &mut Context<Island>) -> AnyElement {
        let tiles = self.tiles();
        if tiles.is_empty() {
            return empty(cx).into_any_element();
        }
        let Layout {
            columns,
            widths,
            pages,
        } = self.layout(&tiles);
        // A tile is as wide as its column, so the two in a column line up.
        let mut wide = vec![0.0; columns.last().map_or(0, |column| column.end)];
        for (column, span) in columns.iter().zip(&widths) {
            for at in column.clone() {
                wide[at] = kit_grid::span_width(*span);
            }
        }
        let count = wide.len();
        let reveal = self.reveal.value / FULL;
        let edit = (self.edit.value / FULL).clamp(0.0, 1.0);
        let mut elements = Vec::new();
        for (index, tile) in tiles.iter().enumerate() {
            // A kit that is off fades in and out with editing.
            let (element, shown) = match tile.on {
                true => (self.tile(index, tile, wide[index], edit, visible, cx), 1.0),
                false => (waiting(index, tile, wide[index], cx), edit),
            };
            elements.push((element, shown));
        }
        if self.editing {
            elements.push((store(wide[count - 1], cx), edit));
        }
        let mut elements = elements.into_iter().enumerate();
        let mut strip = Vec::new();
        for column in &columns {
            let stack = elements
                .by_ref()
                .take(column.len())
                .map(|(index, (element, shown))| {
                    let come = entrance(reveal, index, count);
                    element
                        .relative()
                        .top(px((1.0 - come) * RISE))
                        .opacity(come.min(1.0) * shown)
                });
            strip.push(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap(px(GAP))
                    .children(stack),
            );
        }
        let (stride, _) = self.size();
        let mut strip = strip.into_iter();
        let leaves = pages.iter().map(|page| {
            div()
                .w(px(stride))
                .flex_shrink_0()
                .flex()
                .justify_center()
                .gap(px(GAP))
                .p(px(PAD))
                .children(strip.by_ref().take(page.len()))
        });
        let dots = (pages.len() > 1).then(|| self.dots(pages.len(), cx));
        div()
            .id("kits")
            .size_full()
            .flex()
            .justify_center()
            .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
            .child(
                div()
                    .id("kits-strip")
                    .relative()
                    .w(px(stride))
                    .h_full()
                    .overflow_hidden()
                    .on_scroll(cx.listener(super::strip::scrolled))
                    .child(
                        div()
                            .relative()
                            .left(px(-self.slide.value / FULL * stride))
                            .flex()
                            .children(leaves),
                    )
                    .children(dots),
            )
            .into_any_element()
    }

    /// A card that is on. While editing, a cover over it takes the press, so it is dragged
    /// rather than used, and a badge in its corner takes it off.
    fn tile(
        &self,
        index: usize,
        tile: &Tile,
        width: f32,
        edit: f32,
        visible: bool,
        cx: &mut Context<Island>,
    ) -> Div {
        let card = div()
            .w(px(tile.card.width()))
            .h(px(CARD))
            .opacity(1.0 - 0.45 * edit)
            .child(tile.card.render(visible, cx));
        // The cards sit on the glass itself; their frames show only while editing, to be dragged.
        let frame = div()
            .w(px(width))
            .h(px(CARD))
            .flex_shrink_0()
            .flex()
            .justify_center()
            .rounded(px(RADIUS))
            .bg(white(TILE_ALPHA * edit))
            .border_1()
            .border_color(white(EDGE_ALPHA * edit))
            .child(card);
        if !self.editing {
            return frame;
        }
        let moving = Moving {
            id: tile.id,
            name: tile.name,
            width,
        };
        let cover = div()
            .id(("kit-tile", index))
            .absolute()
            .inset_0()
            .rounded(px(RADIUS))
            .cursor_grab()
            .on_drag(moving, |moving, _, _, cx| cx.new(|_| *moving))
            .drag_over::<Moving>(|cover, _, _, _| cover.border_2().border_color(rgba(0xffffffb3)))
            .on_drop(cx.listener(move |island, moved: &Moving, _, cx| {
                let id = moved.id;
                island.update_kits(cx, |kits, _, cx| {
                    kits.change_lineup(|lineup| lineup.move_to(id, index), cx)
                });
            }));
        let id = tile.id;
        let side = BADGE * edit;
        let badge = div()
            .id(("kit-off", index))
            .absolute()
            .top(px(-5.0 + (BADGE - side) / 2.0))
            .left(px(-5.0 + (BADGE - side) / 2.0))
            .size(px(side))
            .rounded_full()
            .bg(rgb(0xe6e6e6))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|badge| badge.bg(rgb(0xffffff)))
            .child(icon(Icon::Minus, 12.0 * edit, rgb(0x000000)))
            .on_click(cx.listener(move |island, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                island.update_kits(cx, |kits, _, cx| {
                    kits.change_lineup(|lineup| lineup.set(id, false), cx)
                });
            }));
        frame.relative().child(cover).child(badge)
    }
}

/// A kit that is off, while editing: as wide as its tile would be, dashed, and a click puts
/// it on at the end.
fn waiting(index: usize, tile: &Tile, width: f32, cx: &mut Context<Island>) -> Div {
    let id = tile.id;
    let button = div()
        .id(("kit-on", index))
        .size_full()
        .rounded(px(RADIUS))
        .border_1()
        .border_dashed()
        .border_color(rgba(0xffffff38))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .text_size(px(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgba(DIM))
        .cursor_pointer()
        .hover(|button| {
            (button.bg(rgba(TILE)))
                .border_color(rgba(0xffffff66))
                .text_color(rgb(0xffffff))
        })
        .child(icon(Icon::Add, 18.0, rgba(DIM)))
        .child(tile.name)
        .on_click(cx.listener(move |island, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
            island.update_kits(cx, |kits, _, cx| {
                kits.change_lineup(|lineup| lineup.set(id, true), cx)
            });
        }));
    div().w(px(width)).h(px(CARD)).flex_shrink_0().child(button)
}

/// No kit is on: say so, and offer to pick some.
fn empty(cx: &mut Context<Island>) -> Div {
    let add = (!config::get().no_kits).then(|| {
        pill("kits-add", "Add kits").on_click(cx.listener(|island, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
            island.update_kits(cx, |kits, _, _| kits.set_editing(true));
        }))
    });
    div()
        .w_full()
        .h(px(EMPTY))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .text_sm()
        .text_color(rgba(0xffffff99))
        .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
        .child(icon(Icon::Kits, 24.0, rgba(DIM)))
        .child("No kits yet")
        .children(add)
}

/// The last tile while editing, dashed like those of the kits that are off: every kit, with what
/// each does, on the settings page.
fn store(width: f32, cx: &mut Context<Island>) -> Div {
    let button = div()
        .id("kits-store")
        .size_full()
        .rounded(px(RADIUS))
        .border_1()
        .border_dashed()
        .border_color(rgba(0xffffff38))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .text_size(px(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgba(DIM))
        .cursor_pointer()
        .hover(|button| {
            (button.bg(rgba(TILE)))
                .border_color(rgba(0xffffff66))
                .text_color(rgb(0xffffff))
        })
        .child(icon(Icon::Kits, 18.0, rgba(DIM)))
        .child("Kit Store")
        .on_click(cx.listener(|island, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
            island.update_kits(cx, |_, _, _| Some(Effect::OpenStore));
        }));
    div().w(px(width)).h(px(CARD)).flex_shrink_0().child(button)
}

pub(super) fn white(alpha: f32) -> Rgba {
    Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: alpha,
    }
}

fn pill(id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .px(px(10.0))
        .py(px(3.0))
        .rounded_full()
        .bg(rgb(0xffffff))
        .text_color(rgb(0x000000))
        .text_size(px(11.0))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .child(label)
}

/// A card's list keeps the vertical wheel it scrolls by, so the strip under it doesn't slide too.
/// A sideways swipe still reaches the strip and the pager.
pub(super) fn keep_wheel(event: &ScrollEvent, window: &mut Window, cx: &mut App) {
    let delta = event.delta.pixel_delta(window.line_height());
    if delta.y.abs() > delta.x.abs() {
        cx.stop_propagation();
    }
}
