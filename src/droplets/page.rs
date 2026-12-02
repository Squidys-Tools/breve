//! The Widgets page, the tray's third, after Droppy's: every droplet that is on, as a tile in a
//! grid whose rows wrap at the page's widest. Turned to, the tiles come in one after another.
//! Edit lifts the cards' own controls off: a tile is then dragged to reorder, its badge takes it
//! off, the droplets that are off wait as dashed tiles to be clicked on, and Store opens the
//! settings page's Droplet Store.

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, MouseButton, Rgba, Stateful, Window, div,
    prelude::*, px, rgb, rgba,
};

use super::{CARD, CATALOG, Card, Effect, FULL, State, keep_press};
use crate::icons::{Icon, icon};
use crate::{Island, config};
use model::widget_grid::{self, entrance};

const PAD: f32 = 10.0;
const HEADER: f32 = 24.0;
/// Around a card, inside its tile.
const TILE_PAD: f32 = 8.0;
const TILE_HEIGHT: f32 = CARD + 2.0 * TILE_PAD;
/// Between tiles, across and down.
const GAP: f32 = 8.0;
/// The widest a row of tiles may be: three of the first lineup's fit in one.
const ROW: f32 = 700.0;
const RADIUS: f32 = 18.0;
/// The page with no tile on it.
const EMPTY: f32 = crate::frame::TRAY.1;
/// How far a tile rises as it comes in.
const RISE: f32 = 18.0;
/// A tile's fill and edge while editing, and a dashed one's fill under the pointer.
const TILE: u32 = 0xffffff0d;
const TILE_ALPHA: f32 = 0.05;
const EDGE_ALPHA: f32 = 0.08;
const DIM: u32 = 0xffffff80;
/// The badge that takes a tile off, at its fullest.
const BADGE: f32 = 20.0;

/// One tile: a droplet's card, or, while editing, a droplet that is off.
struct Tile<'a> {
    id: &'static str,
    name: &'static str,
    card: &'a dyn Card,
    on: bool,
}

impl Tile<'_> {
    fn width(&self) -> f32 {
        self.card.width() + 2.0 * TILE_PAD
    }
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
            .h(px(TILE_HEIGHT))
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
    fn tiles(&self) -> Vec<Tile<'_>> {
        let on = (self.lineup.ids().iter())
            .filter_map(|id| CATALOG.iter().position(|entry| entry.id == *id))
            .map(|at| (at, true));
        let off = (0..CATALOG.len())
            .filter(|at| self.editing && !self.lineup.contains(CATALOG[*at].id))
            .map(|at| (at, false));
        on.chain(off)
            .filter_map(|(at, on)| {
                let card = self.droplets[at].card()?;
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

    /// The page's size, padding included. With no tile it is as small as the plain tray, and
    /// says so.
    pub(crate) fn size(&self) -> (f32, f32) {
        let widths: Vec<_> = self.tiles().iter().map(Tile::width).collect();
        if widths.is_empty() {
            return (0.0, EMPTY);
        }
        let rows = widget_grid::rows(&widths, ROW, GAP);
        let wide = (rows.iter())
            .map(|row| widget_grid::width(&widths[row.clone()], GAP))
            .fold(0.0, f32::max);
        let count = rows.len() as f32;
        let tall = count * TILE_HEIGHT + (count - 1.0) * GAP;
        (wide + 2.0 * PAD, PAD + HEADER + GAP + tall + PAD)
    }

    /// The page. `visible`: it is on screen, so the cards' redraws are worth booking.
    pub(crate) fn page(&self, visible: bool, cx: &mut Context<Island>) -> AnyElement {
        let tiles = self.tiles();
        if tiles.is_empty() {
            return empty(cx).into_any_element();
        }
        let widths: Vec<_> = tiles.iter().map(Tile::width).collect();
        let rows = widget_grid::rows(&widths, ROW, GAP);
        let count = tiles.len();
        let reveal = self.reveal.value / FULL;
        let edit = (self.edit.value / FULL).clamp(0.0, 1.0);
        let mut tiles = tiles.into_iter().enumerate();
        let mut grid = Vec::new();
        for row in rows {
            let mut line = Vec::new();
            for (index, tile) in tiles.by_ref().take(row.len()) {
                let come = entrance(reveal, index, count);
                // A droplet that is off fades in and out with editing.
                let (element, shown) = match tile.on {
                    true => (self.tile(index, &tile, edit, visible, cx), 1.0),
                    false => (waiting(index, &tile, cx), edit),
                };
                line.push(
                    element
                        .relative()
                        .top(px((1.0 - come) * RISE))
                        .opacity(come.min(1.0) * shown),
                );
            }
            grid.push(div().flex().justify_center().gap(px(GAP)).children(line));
        }
        div()
            .id("widgets")
            .size_full()
            .flex()
            .flex_col()
            .p(px(PAD))
            .gap(px(GAP))
            .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
            .child(self.header(cx))
            .children(grid)
            .into_any_element()
    }

    fn header(&self, cx: &mut Context<Island>) -> Div {
        let editing = self.editing;
        // Only editing says what it is for; at rest the cards speak for themselves.
        let label = match (editing, self.lineup.ids().is_empty()) {
            (false, _) => None,
            (true, true) => Some("Pick widgets"),
            (true, false) => Some("Drag to reorder"),
        };
        div()
            .h(px(HEADER))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .px(px(4.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgba(DIM))
                    .children(label),
            )
            .children((!config::get().no_widgets).then(|| {
                let label = if editing { "Done" } else { "Edit" };
                let done = pill("widgets-edit", label, editing).on_click(cx.listener(
                    move |island, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        island.update_droplets(cx, |droplets, _, _| droplets.set_editing(!editing));
                    },
                ));
                div()
                    .flex()
                    .gap(px(6.0))
                    .when(editing, |pills| pills.child(store(cx)))
                    .child(done)
            }))
    }

    /// A card that is on. While editing, a cover over it takes the press, so it is dragged
    /// rather than used, and a badge in its corner takes it off.
    fn tile(
        &self,
        index: usize,
        tile: &Tile,
        edit: f32,
        visible: bool,
        cx: &mut Context<Island>,
    ) -> Div {
        let width = tile.width();
        let card = div()
            .w(px(tile.card.width()))
            .h(px(CARD))
            .opacity(1.0 - 0.45 * edit)
            .child(tile.card.render(visible, cx));
        // The cards sit on the glass itself; their frames show only while editing, to be dragged.
        let frame = div()
            .w(px(width))
            .h(px(TILE_HEIGHT))
            .flex_shrink_0()
            .p(px(TILE_PAD))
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
            .id(("widget-tile", index))
            .absolute()
            .inset_0()
            .rounded(px(RADIUS))
            .cursor_grab()
            .on_drag(moving, |moving, _, _, cx| cx.new(|_| *moving))
            .drag_over::<Moving>(|cover, _, _, _| cover.border_2().border_color(rgba(0xffffffb3)))
            .on_drop(cx.listener(move |island, moved: &Moving, _, cx| {
                let id = moved.id;
                island.update_droplets(cx, |droplets, _, cx| {
                    droplets.change_lineup(|lineup| lineup.move_to(id, index), cx)
                });
            }));
        let id = tile.id;
        let side = BADGE * edit;
        let badge = div()
            .id(("widget-off", index))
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
                island.update_droplets(cx, |droplets, _, cx| {
                    droplets.change_lineup(|lineup| lineup.set(id, false), cx)
                });
            }));
        frame.relative().child(cover).child(badge)
    }
}

/// A droplet that is off, while editing: as wide as its card would be, dashed, and a click puts
/// it on at the end.
fn waiting(index: usize, tile: &Tile, cx: &mut Context<Island>) -> Div {
    let id = tile.id;
    let button = div()
        .id(("widget-on", index))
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
            island.update_droplets(cx, |droplets, _, cx| {
                droplets.change_lineup(|lineup| lineup.set(id, true), cx)
            });
        }));
    div()
        .w(px(tile.width()))
        .h(px(TILE_HEIGHT))
        .flex_shrink_0()
        .child(button)
}

/// No widget is on: say so, and offer to pick some.
fn empty(cx: &mut Context<Island>) -> Div {
    let add = (!config::get().no_widgets).then(|| {
        pill("widgets-add", "Add widgets", true).on_click(cx.listener(
            |island, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                island.update_droplets(cx, |droplets, _, _| droplets.set_editing(true));
            },
        ))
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
        .child(icon(Icon::Widgets, 24.0, rgba(DIM)))
        .child("No widgets yet")
        .children(add)
}

/// "Store", while editing: every droplet, with what each does, on the settings page.
fn store(cx: &mut Context<Island>) -> Stateful<Div> {
    pill("widgets-store", "Store", false).on_click(cx.listener(|island, _: &ClickEvent, _, cx| {
        cx.stop_propagation();
        island.update_droplets(cx, |_, _, _| Some(Effect::OpenStore));
    }))
}

fn white(alpha: f32) -> Rgba {
    Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: alpha,
    }
}

fn pill(id: &'static str, label: &'static str, primary: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .px(px(10.0))
        .py(px(3.0))
        .rounded_full()
        .text_size(px(11.0))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .map(|pill| match primary {
            true => pill.bg(rgb(0xffffff)).text_color(rgb(0x000000)),
            false => pill
                .bg(rgba(0xffffff1a))
                .hover(|pill| pill.bg(rgba(0xffffff2e))),
        })
        .child(label)
}
