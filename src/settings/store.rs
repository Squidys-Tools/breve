//! The Droplet Store, a section of the settings page, after Droppy's: every droplet topsy has,
//! on shelves, each with a line about it and a switch; a click on one opens its page. Switched on,
//! it joins the end of the Widgets page's lineup. The list glides under the wheel, its rows come
//! in one after another, a droplet's page slides in, and a switch's knob springs across; each
//! motion books frames only until it settles.

use gpui::{
    Context, Div, ElementId, FontWeight, ScrollWheelEvent, Stateful, div, prelude::*, px, rgb, rgba,
};

use super::controls::{DIM, FILL, HAIRLINE, PAD_Y, pressable, switch_at};
use super::page::{Effect, State};
use crate::Island;
use crate::droplets::{CATALOG, Category, Entry, entry};
use crate::icons::{Icon, icon};
use model::smooth_scroll::SmoothScroll;
use model::spring::{Spring, SpringConfig};
use model::widget_grid::entrance;

/// The settings page's height while the Store shows: room for a shelf of droplets.
pub(super) const HEIGHT: f32 = 320.0;
/// The filters, or the way back, above the list.
const HEADER: f32 = 24.0;
const GAP: f32 = 8.0;
/// Every droplet's row in the list.
const ROW: f32 = 44.0;
/// The list's window onto its rows.
const VIEWPORT: f32 = HEIGHT - 2.0 * PAD_Y - HEADER - GAP;
/// How far a row rises, and a droplet's page slides, as it comes in.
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
    /// The droplet whose page is open, by id; none for the list.
    open: Option<&'static str>,
    scroll: SmoothScroll,
    /// 0 to 100 as the list's rows come in, one after another.
    reveal: Spring,
    /// 0 to 100 as a droplet's page slides in.
    turn: Spring,
    /// The switch flipped last, its knob from 0 (off) to 100 (on).
    flip: Option<(&'static str, Spring)>,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            filter: Filter::All,
            open: None,
            scroll: SmoothScroll::default(),
            reveal: Spring::new(FULL, REVEAL),
            turn: Spring::new(FULL, SpringConfig::ISLAND),
            flip: None,
        }
    }
}

impl Store {
    /// The list comes on screen, or changes under the filter: from the top, its rows coming in.
    pub(super) fn shown(&mut self) {
        self.open = None;
        self.scroll.reset();
        self.reveal = Spring::new(0.0, REVEAL);
        self.reveal.set_target(FULL);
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

    fn open(&mut self, id: Option<&'static str>) -> Option<Effect> {
        match id {
            Some(_) => {
                self.store.open = id;
                self.store.scroll.reset();
                self.store.turn = Spring::new(0.0, SpringConfig::ISLAND);
                self.store.turn.set_target(FULL);
            }
            None => self.store.shown(),
        }
        Some(Effect::Redraw)
    }

    /// The droplets the list shows, with their places in the catalog.
    fn listed(&self) -> impl Iterator<Item = (usize, &'static Entry)> + '_ {
        (CATALOG.iter().enumerate())
            .filter(|(_, entry)| (self.store.filter).lists(entry, self.lineup.contains(entry.id)))
    }

    fn wheel(&mut self, delta: f32) -> Option<Effect> {
        let content = match self.store.open {
            Some(_) => 0.0,
            None => self.listed().count() as f32 * ROW,
        };
        self.store.scroll.fit(content, VIEWPORT);
        self.store.scroll.wheel(delta);
        Some(Effect::Redraw)
    }

    /// Switch droplet `id` on or off, its knob springing across.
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

    /// The Store: a droplet's page, or the shelves.
    pub(super) fn store(&self, cx: &mut Context<Island>) -> Div {
        let body = match self.store.open.and_then(entry) {
            Some(entry) => self.droplet_page(entry, cx),
            None => self.list(cx),
        };
        let header = match self.store.open {
            Some(_) => self.back(cx),
            None => self.filters(cx),
        };
        let viewport = div()
            .id("store")
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .on_scroll_wheel(cx.listener(|island, event: &ScrollWheelEvent, window, cx| {
                let delta = event.delta.pixel_delta(window.line_height());
                let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
                // Up and down is the list's; sideways still turns the tray's page.
                if dy.abs() > dx.abs() {
                    cx.stop_propagation();
                    island.update_settings(cx, |state, _| state.wheel(dy));
                }
            }))
            .child(
                div()
                    .relative()
                    .top(px(-self.store.scroll.offset()))
                    .child(body),
            );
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
        let shelves = (Category::ALL.into_iter())
            .filter(|category| CATALOG.iter().any(|entry| entry.category == *category))
            .map(Filter::Category);
        let chips = [Filter::All, Filter::Added]
            .into_iter()
            .chain(shelves)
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

    /// A droplet on a shelf: a click opens its page.
    fn row(&self, at: usize, entry: &'static Entry, cx: &mut Context<Island>) -> Stateful<Div> {
        let id = entry.id;
        pressable(div().id(("store-row", at)), cx, move |state| {
            state.open(Some(id))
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
                        .text_size(px(10.5))
                        .text_color(rgba(DIM))
                        .truncate()
                        .child(entry.tagline),
                ),
        )
        .child(self.switch_for(("store-switch", at), entry.id, cx))
    }

    fn back(&self, cx: &mut Context<Island>) -> Div {
        let back = pressable(div().id("store-back"), cx, |state| state.open(None))
            .flex()
            .items_center()
            .gap(px(2.0))
            .pl(px(2.0))
            .pr(px(9.0))
            .py(px(3.0))
            .rounded_full()
            .text_size(px(11.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgba(0xffffffb3))
            .hover(|back| back.bg(rgba(FILL)).text_color(rgb(0xffffff)))
            .child(icon(Icon::ChevronLeft, 14.0, rgba(0xffffffb3)))
            .child("Store");
        div().flex().child(back)
    }

    /// A droplet's own page: what it does and what it needs.
    fn droplet_page(&self, entry: &'static Entry, cx: &mut Context<Island>) -> Div {
        let title = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .pb(px(10.0))
            .border_b_1()
            .border_color(rgba(HAIRLINE))
            .child(badge(entry.icon, 44.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(entry.name),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(rgba(DIM))
                            .child(format!("{} · Built into topsy", entry.category.label())),
                    ),
            )
            .child(self.switch_for("store-page-switch", entry.id, cx));
        let fact = |label: &'static str, value: &'static str| {
            div()
                .flex()
                .gap(px(10.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(rgba(HAIRLINE))
                .child(
                    div()
                        .w(px(72.0))
                        .flex_none()
                        .text_color(rgba(DIM))
                        .child(label),
                )
                .child(div().flex_1().min_w_0().child(value))
        };
        let turn = self.store.turn.value / FULL;
        div()
            .relative()
            .left(px((1.0 - turn) * SLIDE))
            .opacity(turn.clamp(0.0, 1.0))
            .flex()
            .flex_col()
            .px(px(6.0))
            .child(title)
            .child(
                div()
                    .py(px(10.0))
                    .text_size(px(11.5))
                    .line_height(px(17.0))
                    .text_color(rgba(0xffffffd9))
                    .child(entry.description),
            )
            .child(fact("Needs", entry.needs.unwrap_or("Nothing beyond topsy")))
    }

    /// Its on and off switch.
    fn switch_for(
        &self,
        element: impl Into<ElementId>,
        id: &'static str,
        cx: &mut Context<Island>,
    ) -> Stateful<Div> {
        let on = self.lineup.contains(id);
        let knob = match self.store.flip {
            Some((flipped, knob)) if flipped == id && (knob.target == FULL) == on => {
                knob.value / FULL
            }
            Some(_) | None => f32::from(u8::from(on)),
        };
        pressable(div().id(element), cx, move |state| state.flip(id, !on))
            .p(px(4.0))
            .child(switch_at(knob))
    }
}

/// A droplet's icon on a rounded tile, `size` square.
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
