//! The ledge's chips past the first page: a row that a swipe, the wheel or a dot turns a whole page at a
//! time. A file that lands past the page that shows leaves the row where it is, and its page's dot
//! swells instead. The rules are in `model::ledge` and `model::pages`.

use gpui::{
    ClickEvent, Context, Div, MouseButton, MouseDownEvent, ScrollEvent, Window, div, prelude::*,
};

use crate::Island;
use crate::island::chip::CHIP;
use crate::paging::{self, DOT, DOT_CELL};
use model::ledge::{self, PAGE};
use model::pages::Pages;
use model::spring::{Spring, SpringConfig};

/// Between chips.
const GAP: f32 = 6.0;
/// From one chip's left edge to the next one's.
pub(in crate::island) const PITCH: f32 = CHIP.0 + GAP;
/// The row's width, a page of chips and the gap after it.
pub(in crate::island) const ROW: f32 = PAGE as f32 * PITCH;
/// The most room the dots take, between the header's buttons.
const DOTS: f32 = 240.0;
/// Critically damped, so the chips stop where they belong without bouncing.
const TURN: SpringConfig = SpringConfig {
    stiffness: 300.0,
    damping: 34.6,
    mass: 1.0,
};
/// A dot's swell: pushed off, it rises once and sinks back.
const SWELL: SpringConfig = SpringConfig {
    stiffness: 64.0,
    damping: 16.0,
    mass: 1.0,
};
/// The spring's place where the dot is at its largest, and the push that takes it just there.
const SWOLLEN: f32 = 100.0;
const PUSH: f32 = SWOLLEN * 8.0 * std::f32::consts::E;

pub(crate) struct Strip {
    pages: Pages,
    /// How far the row has moved along, in pixels.
    slide: Spring,
    /// The page a file last landed on, and how far its dot has swollen.
    landed: usize,
    swell: Spring,
}

impl Default for Strip {
    fn default() -> Self {
        Self {
            pages: Pages::default(),
            slide: Spring::new(0.0, TURN),
            landed: 0,
            swell: Spring::new(0.0, SWELL),
        }
    }
}

impl Strip {
    pub(in crate::island) fn step(&mut self, dt: f32) -> bool {
        self.slide.step(dt) | self.swell.step(dt)
    }

    /// How far the row has moved along.
    pub(in crate::island) fn along(&self) -> f32 {
        self.slide.value
    }

    /// Turn to page `at` of `count` chips', or the last there is. Off screen it is there at once.
    pub(in crate::island) fn show(&mut self, at: usize, count: usize, on_screen: bool) {
        self.pages.show(at, ledge::pages(count));
        self.slide.set_target(self.pages.at() as f32 * ROW);
        if !on_screen {
            self.slide = Spring::new(self.slide.target, TURN);
        }
    }

    /// The ledge holds `count` chips now: a page that has gone gives way to the last.
    pub(in crate::island) fn refit(&mut self, count: usize, on_screen: bool) {
        self.show(self.pages.at(), count, on_screen);
    }

    /// The last of `count` chips has just landed. On screen its dot says so, unless its page shows;
    /// off screen the row waits on its page.
    pub(in crate::island) fn landed(&mut self, count: usize, on_screen: bool) {
        let page = ledge::page_of(count.saturating_sub(1));
        if !on_screen {
            self.show(page, count, false);
        } else if page != self.pages.at() {
            self.landed = page;
            self.swell.velocity = PUSH;
        }
    }
}

impl Island {
    /// A dot for each page in the header's empty middle, the one that shows brighter; a click turns
    /// to it. None while the chips fit on one page.
    pub(in crate::island) fn ledge_dots(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (strip, count) = (&self.pager.chips, ledge::pages(self.ledge.len()));
        if count < 2 {
            return None;
        }
        let cell = (DOTS / count as f32).clamp(DOT, DOT_CELL);
        let dots = (0..count).map(|at| {
            let swell = match at == strip.landed {
                true => (strip.swell.value / SWOLLEN).clamp(0.0, 1.0),
                false => 0.0,
            };
            paging::dot(("ledge-page", at), cell, at == strip.pages.at(), swell)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_, _: &MouseDownEvent, _window, cx| cx.stop_propagation()),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    cx.stop_propagation();
                    this.pager.chips.show(at, this.ledge.len(), true);
                    cx.notify();
                }))
        });
        Some(
            div()
                .absolute()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .children(dots),
        )
    }

    /// A scroll over the chips turns their page; past the last or before the first, the island's.
    pub(in crate::island) fn scroll_chips(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (strip, count) = (&mut self.pager.chips, self.ledge.len());
        if paging::scroll(&mut strip.pages, ledge::pages(count), event, window, cx) {
            strip.refit(count, true);
            cx.notify();
        }
    }
}
