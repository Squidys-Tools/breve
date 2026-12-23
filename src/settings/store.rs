//! The Kit Store, a section of the settings page, after Droppy's: every kit breve has,
//! on ledges, each with a line on what it does, what it reaches beyond breve for, and a switch.
//! A click anywhere on its row flips it; switched on, it joins the end of the Kits page's
//! lineup. A kit with options has a gear that opens its pane (`pane`). The list glides under
//! the wheel, its rows come in one after another, a pane slides in, and a switch's knob springs
//! across; each motion books frames only until it settles.

use gpui::{
    Context, Div, FontWeight, ScrollEvent, Stateful, div, linear_color_stop, linear_gradient,
    prelude::*, px, rgb, rgba, size,
};

use super::controls::{DIM, FILL, FILL_HOVER, PAD_Y, pressable, switch_at};
use super::page::{Effect, State};
use crate::Island;
use crate::icons::{Icon, icon};
use crate::kits::{CATALOG, Category, Entry};
use model::kit_grid::entrance;
use model::smooth_scroll::SmoothScroll;
use model::spring::{Spring, SpringConfig};

/// The settings page's height while the Store shows: room for a ledge of kits.
pub(super) const HEIGHT: f32 = 320.0;
/// The filters above the list.
const HEADER: f32 = 24.0;
const GAP: f32 = 8.0;
/// Every kit's row in the list.
const ROW: f32 = 44.0;
/// The list's window onto its rows.
const VIEWPORT: f32 = HEIGHT - 2.0 * PAD_Y - HEADER - GAP;
/// The fade over the top of a scrolled list.
const FADE: f32 = 14.0;
/// How far a row rises, and a pane slides, as it comes in.
const RISE: f32 = 10.0;
const SLIDE: f32 = 24.0;
/// Where the springs below rest when all the way in.
const FULL: f32 = 100.0;
/// Softer than the island's, so the rows' stagger reads.
const REVEAL: SpringConfig = SpringConfig {
    stiffness: 220.0,
    damping: 24.0,
    mass: 1.0,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Filter {
    All,
    Added,
    Category(Category),
}

impl Filter {
    fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Added => "Added",
            Filter::Category(category) => category.label(),
        }
    }

    fn lists(self, entry: &Entry, on: bool) -> bool {
        match self {
            Filter::All => true,
            Filter::Added => on,
            Filter::Category(category) => entry.category == category,
        }
    }
}

pub(crate) struct Store {
    filter: Filter,
    scroll: SmoothScroll,
    /// 0 to 100 as the list's rows come in, one after another.
    reveal: Spring,
    /// The switch flipped last, its knob from 0 (off) to 100 (on).
    flip: Option<(&'static str, Spring)>,
    /// The kit whose pane is open, by its place in the catalog; none for the list.
    pane: Option<usize>,
    /// 0 to 100 as a pane slides in.
    turn: Spring,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            filter: Filter::All,
            scroll: SmoothScroll::default(),
            reveal: Spring::new(FULL, REVEAL),
            flip: None,
            pane: None,
            turn: Spring::new(FULL, SpringConfig::ISLAND),
        }
    }
}

impl Store {
    /// The list comes on screen, or changes under the filter: from the top, its rows coming in.
    pub(super) fn shown(&mut self) {
        self.pane = None;
        self.scroll.reset();
        self.reveal = Spring::new(0.0, REVEAL);
        self.reveal.set_target(FULL);
    }

    /// Kit `at`'s pane slides in over the list.
    pub(super) fn open(&mut self, at: usize) {
        self.pane = Some(at);
        self.scroll.reset();
        self.turn = Spring::new(0.0, SpringConfig::ISLAND);
        self.turn.set_target(FULL);
    }

    /// Advance its motion; true while any of it still moves.
    pub(super) fn step(&mut self, dt: f32) -> bool {
        let flip = self.flip.as_mut().is_some_and(|(_, knob)| knob.step(dt));
        self.scroll.step(dt) | self.reveal.step(dt) | self.turn.step(dt) | flip
    }
}

impl State {
    fn filter(&mut self, filter: Filter) -> Option<Effect> {
        self.store.filter = filter;
        self.store.shown();
        Some(Effect::Redraw)
    }

    /// The kits the list shows, with their places in the catalog.
    fn listed(&self) -> impl Iterator<Item = (usize, &'static Entry)> + '_ {
        (CATALOG.iter().enumerate())
            .filter(|(_, entry)| (self.store.filter).lists(entry, self.lineup.contains(entry.id)))
    }

    fn wheel(&mut self, delta: f32) -> Option<Effect> {
        let content = match self.store.pane {
            Some(_) => 0.0,
            None => self.listed().count() as f32 * ROW,
        };
        self.store.scroll.fit(content, VIEWPORT);
        self.store.scroll.wheel(delta);
        Some(Effect::Redraw)
    }

    /// Switch kit `id` on or off, its knob springing across.
    fn flip(&mut self, id: &'static str, on: bool) -> Option<Effect> {
        let (from, to) = if on { (0.0, FULL) } else { (FULL, 0.0) };
        let mut knob = Spring::new(from, SpringConfig::ISLAND);
        knob.set_target(to);
        self.store.flip = Some((id, knob));
        let effect = self.change_lineup(|lineup| lineup.set(id, on));
        let content = self.listed().count() as f32 * ROW;
        self.store.scroll.fit(content, VIEWPORT);
        effect.or(Some(Effect::Redraw))
    }

    /// The Store: its filters over the list, or a kit's pane.
    pub(super) fn store(&self, cx: &mut Context<Island>) -> Div {
        let (header, body) = match self.store.pane {
            Some(at) => {
                let turn = self.store.turn.value / FULL;
                let pane = (self.pane(at, cx).relative())
                    .left(px((1.0 - turn) * SLIDE))
                    .opacity(turn.clamp(0.0, 1.0));
                (self.pane_header(at, cx), pane)
            }
            None => (self.filters(cx), self.list(cx)),
        };
        let viewport = div()
            .id("store")
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .on_scroll(cx.listener(|island, event: &ScrollEvent, window, cx| {
                let delta = event.delta.pixel_delta(
                    window.line_height(),
                    size(window.viewport_size().width, px(VIEWPORT)),
                );
                let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
                // Up and down is the list's; sideways still turns the open notch's page.
                if dy.abs() > dx.abs() {
                    cx.stop_propagation();
                    island.update_settings(cx, |state, _| state.wheel(dy));
                }
            }))
            .relative()
            .child(
                div()
                    .relative()
                    .top(px(-self.store.scroll.offset()))
                    .child(body),
            )
            .when(self.store.scroll.offset() > 0.5, |viewport| {
                viewport.child(fade())
            });
        div()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(GAP))
            .child(
                div()
                    .h(px(HEADER))
                    .flex_none()
                    .flex()
                    .items_center()
                    .child(header),
            )
            .child(viewport)
    }

    fn filters(&self, cx: &mut Context<Island>) -> Div {
        let ledges = (Category::ALL.into_iter())
            .filter(|category| CATALOG.iter().any(|entry| entry.category == *category))
            .map(Filter::Category);
        let chips = [Filter::All, Filter::Added]
            .into_iter()
            .chain(ledges)
            .enumerate()
            .map(|(at, filter)| {
                let current = filter == self.store.filter;
                pressable(div().id(("store-filter", at)), cx, move |state| {
                    state.filter(filter)
                })
                .flex_none()
                .px(px(9.0))
                .py(px(3.0))
                .rounded_full()
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .map(|chip| match current {
                    true => chip.bg(rgb(0xffffff)).text_color(rgb(0x000000)),
                    false => chip
                        .bg(rgba(FILL))
                        .text_color(rgba(0xffffffb3))
                        .hover(|chip| chip.text_color(rgb(0xffffff))),
                })
                .child(filter.label())
            });
        div().flex().flex_wrap().gap(px(5.0)).children(chips)
    }

    fn list(&self, cx: &mut Context<Island>) -> Div {
        let listed: Vec<_> = self.listed().collect();
        let (count, reveal) = (listed.len(), self.store.reveal.value / FULL);
        let rows: Vec<_> = (listed.into_iter().enumerate())
            .map(|(index, (at, entry))| {
                let come = entrance(reveal, index, count);
                (self.row(at, entry, cx).relative())
                    .top(px((1.0 - come) * RISE))
                    .opacity(come.min(1.0))
            })
            .collect();
        let empty = rows.is_empty().then(|| {
            div()
                .py(px(24.0))
                .flex()
                .justify_center()
                .text_color(rgba(DIM))
                .child("Nothing added yet")
        });
        div().flex().flex_col().children(rows).children(empty)
    }

    /// A kit on a ledge: a click anywhere on it flips its switch.
    fn row(&self, at: usize, entry: &'static Entry, cx: &mut Context<Island>) -> Stateful<Div> {
        let (id, on) = (entry.id, self.lineup.contains(entry.id));
        let gear = (!entry.options.is_empty()).then(|| {
            pressable(div().id(("store-gear", at)), cx, move |state| {
                state.open_pane(Some(at))
            })
            .size(px(24.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .hover(|gear| gear.bg(rgba(FILL_HOVER)))
            .child(icon(Icon::Settings, 13.0, rgba(DIM)))
        });
        let needs = entry.needs.map(|needs| {
            (div().flex_none().text_color(rgba(0xffffffb3))).child(format!("· {needs}"))
        });
        pressable(div().id(("store-row", at)), cx, move |state| {
            state.flip(id, !on)
        })
        .h(px(ROW))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(10.0))
        .px(px(6.0))
        .rounded(px(10.0))
        .hover(|row| row.bg(rgba(0xffffff0d)))
        .child(badge(entry.icon, 30.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(entry.name),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(4.0))
                        .text_size(px(10.5))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(rgba(DIM))
                                .child(entry.line),
                        )
                        .children(needs),
                ),
        )
        .children(gear)
        .child(div().p(px(4.0)).child(switch_at(self.knob(id, on))))
    }

    /// Where kit `id`'s knob is, 0 off to 1 on: mid-spring if it was just flipped.
    fn knob(&self, id: &'static str, on: bool) -> f32 {
        match self.store.flip {
            Some((flipped, knob)) if flipped == id && (knob.target == FULL) == on => {
                knob.value / FULL
            }
            Some(_) | None => f32::from(u8::from(on)),
        }
    }
}

/// Over the top of a scrolled list, so rows slip under the filters instead of being cut. The top
/// of the notch is solid black in every look, so black blends into it.
fn fade() -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(FADE))
        .bg(linear_gradient(
            180.0,
            linear_color_stop(rgba(0x000000ff), 0.0),
            linear_color_stop(rgba(0x00000000), 1.0),
        ))
}

/// A kit's icon on a rounded tile, `size` square.
fn badge(glyph: Icon, size: f32) -> Div {
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(size * 0.3))
        .bg(rgba(0xffffff1f))
        .border_1()
        .border_color(rgba(0xffffff14))
        .child(icon(glyph, size * 0.55, rgb(0xffffff)))
}
