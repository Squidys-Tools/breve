//! The Kits page's strip past four tiles: whole pages that a swipe, the wheel or a dot turns one
//! at a time and that spring into place, never left part way. The rules are `model::pages`'.

use gpui::{ClickEvent, Context, Div, ScrollEvent, Window, div, prelude::*, px};

use super::page::{DOTS, PAD};
use super::{FULL, State};
use crate::Island;
use crate::paging::{self, DOT_CELL};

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
            let shown = at == self.pages.at();
            paging::dot(("kit-page", at), DOT_CELL, shown, 0.0).on_click(cx.listener(
                move |island, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    island.update_kits(cx, |kits, _, _| {
                        kits.turn(at);
                        None
                    });
                    cx.notify();
                },
            ))
        });
        div()
            .absolute()
            .bottom(px((PAD + DOTS - DOT_CELL) / 2.0))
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
    island.update_kits(cx, |kits, _, cx| {
        let count = kits.page_count();
        if paging::scroll(&mut kits.pages, count, event, window, cx) {
            kits.turn(kits.pages.at());
            cx.notify();
        }
        None
    });
}
