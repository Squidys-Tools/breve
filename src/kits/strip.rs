//! The Kits page's strip past four tiles: whole pages that a swipe, the wheel or a dot turns one
//! at a time and that spring into place, never left part way. The rules are `model::kit_grid`'s.

use std::time::Instant;

use gpui::{ClickEvent, Context, Div, ScrollDelta, ScrollEvent, Window, div, prelude::*, px};

use super::page::{DOTS, PAD, white};
use super::{FULL, State};
use crate::Island;
use model::kit_grid::Scrolled;

const DOT: f32 = 6.0;
/// Around a dot, so it is easier to hit.
const DOT_PAD: f32 = 3.0;

impl State {
    /// How many pages the strip has.
    pub(super) fn page_count(&self) -> usize {
        self.layout(&self.tiles()).pages.len()
    }

    /// Spring to page `at`, or the last if there are fewer now.
    pub(super) fn turn(&mut self, at: usize) {
        self.pages.show(at, self.page_count());
        self.slide.set_target(self.pages.at() as f32 * FULL);
    }

    /// A dot for each page under the tiles, the one that shows brighter; a click turns to it.
    pub(super) fn dots(&self, count: usize, cx: &mut Context<Island>) -> Div {
        let dots = (0..count).map(|at| {
            let alpha = if at == self.pages.at() { 0.9 } else { 0.3 };
            div()
                .id(("kit-page", at))
                .p(px(DOT_PAD))
                .cursor_pointer()
                .child(div().size(px(DOT)).rounded_full().bg(white(alpha)))
                .on_click(cx.listener(move |island, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    island.update_kits(cx, |kits, _, _| {
                        kits.turn(at);
                        None
                    });
                    cx.notify();
                }))
        });
        div()
            .absolute()
            .bottom(px((PAD + DOTS - DOT) / 2.0 - DOT_PAD))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .children(dots)
    }
}

/// A scroll over the strip turns it a page, once it has gone far enough, and the rest of that swipe
/// stays with it. Past the last page or before the first, it reaches the island, which turns its own.
pub(super) fn scrolled(
    island: &mut Island,
    event: &ScrollEvent,
    window: &mut Window,
    cx: &mut Context<Island>,
) {
    let delta = event
        .delta
        .pixel_delta(window.line_height(), window.viewport_size());
    let notch = match event.delta {
        ScrollDelta::Lines(_) | ScrollDelta::Pages(_) => true,
        ScrollDelta::Pixels(_) => false,
    };
    let mut scrolled = Scrolled::Passed;
    island.update_kits(cx, |kits, _, _| {
        let count = kits.page_count();
        let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
        scrolled = kits.pages.scroll(dx, dy, notch, count, Instant::now());
        if scrolled == Scrolled::Turned {
            kits.turn(kits.pages.at());
        }
        None
    });
    match scrolled {
        Scrolled::Turned => {
            cx.stop_propagation();
            cx.notify();
        }
        Scrolled::Kept => cx.stop_propagation(),
        Scrolled::Passed => {}
    }
}
