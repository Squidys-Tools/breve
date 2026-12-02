//! The Droplet Store, a section of the settings page, after Droppy's: every droplet topsy has,
//! on shelves, each with a line about it and a switch; a click on one opens its page. Switched on,
//! it joins the end of the Widgets page's lineup.

use gpui::{
    Context, Div, ElementId, FontWeight, Pixels, Point, ScrollHandle, Stateful, div, point,
    prelude::*, px, rgb, rgba,
};

use super::controls::{DIM, FILL, HAIRLINE, pressable, switch};
use super::page::{Effect, State};
use crate::Island;
use crate::droplets::{CATALOG, Category, Entry, entry};
use crate::icons::{Icon, icon};

/// The settings page's height while the Store shows: room for a shelf of droplets.
pub(super) const HEIGHT: f32 = 320.0;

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
    scroll: ScrollHandle,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            filter: Filter::All,
            open: None,
            scroll: ScrollHandle::new(),
        }
    }
}

impl Store {
    /// A vertical wheel turn over the list scrolls it, and never turns the tray's page.
    pub(super) fn takes_scroll(&self, position: Point<Pixels>, dx: f32, dy: f32) -> bool {
        dy.abs() > dx.abs() && self.scroll.bounds().contains(&position)
    }

    pub(super) fn close(&mut self) {
        self.open = None;
        self.to_top();
    }

    fn to_top(&self) {
        self.scroll.set_offset(point(px(0.0), px(0.0)));
    }
}

impl State {
    fn filter(&mut self, filter: Filter) -> Option<Effect> {
        self.store.filter = filter;
        self.store.open = None;
        self.store.to_top();
        Some(Effect::Redraw)
    }

    fn open(&mut self, id: Option<&'static str>) -> Option<Effect> {
        self.store.open = id;
        self.store.to_top();
        Some(Effect::Redraw)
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
        div()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(header)
            .child(
                div()
                    .id("store")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.store.scroll)
                    .child(body),
            )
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
        let rows: Vec<_> = (CATALOG.iter().enumerate())
            .filter(|(_, entry)| (self.store.filter).lists(entry, self.lineup.contains(entry.id)))
            .map(|(at, entry)| self.row(at, entry, cx))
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
        .flex()
        .items_center()
        .gap(px(10.0))
        .px(px(6.0))
        .py(px(5.0))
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
        div()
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
        pressable(div().id(element), cx, move |state| {
            state.change_lineup(|lineup| lineup.set(id, !on))
        })
        .p(px(4.0))
        .child(switch(on))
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
