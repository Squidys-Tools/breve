//! The open notch's pages, after Droppy's: Home (Now Playing), the ledge, the kits and the
//! settings, one at a time. A capsule hanging under every open notch shows which is up and switches
//! them, and a sideways swipe (a touchpad, a tilt wheel, Shift and the wheel) turns them. The
//! rules are in `model::pager`.

use std::time::Instant;

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, Glass, MouseButton, MouseDownEvent, Rgba,
    ScrollEvent, ScrollHandle, Window, div, prelude::*, px, rgb, rgba,
};

use crate::flip::pointer;
use crate::frame::{CAPSULE, Held, STRIP};
use crate::icons::{Icon, icon};
use crate::island::COLLAPSE_AFTER_LEAVE;
use crate::{Island, Mode, config, log, sheen};
use model::knob::{Drawn, Knob};
use model::pager::{Page, Swipe};
use model::spring::{Spring, SpringConfig};

/// Inside the capsule's 1 px edge.
const INSET: f32 = 3.0;
const INNER: (f32, f32) = (
    CAPSULE.0 - 2.0 * (INSET + 1.0),
    CAPSULE.1 - 2.0 * (INSET + 1.0),
);
/// One page's button. The content slides by as much when the page turns.
const SEGMENT: f32 = INNER.0 / Page::ALL.len() as f32;
/// How far the highlight goes from the first page to the last.
const TRAVEL: f32 = INNER.0 - SEGMENT;
/// The highlight widens by less than it grows taller, over its neighbours.
const WIDENS: f32 = 0.5;
/// How much of what is round it the drop's edges show: `SQUEEZE` in the lens's shaders.
const SQUEEZE: f32 = 0.11;
const ACTIVE: u32 = 0xffffff2e;
const DIM: u32 = 0xffffffb3;

pub struct State {
    page: Page,
    /// How far the content sits from its place, in pixels; springs back to 0 after a turn.
    slide: Spring,
    /// The highlight under the page that is up: a drop of glass while it is held, or on its way.
    highlight: Knob,
    /// The room under the notch for the capsule, springing out and back with it.
    strip: Spring,
    swipe: Swipe,
    /// The ledge's chips, which take a swipe until they can scroll no further.
    pub chips: ScrollHandle,
    /// The pages are on screen: they stay while the notch folds from them.
    pub shown: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            page: Page::Home,
            slide: Spring::new(0.0, SpringConfig::ISLAND),
            highlight: resting(Page::Home),
            strip: Spring::new(0.0, SpringConfig::ISLAND),
            swipe: Swipe::default(),
            chips: ScrollHandle::new(),
            shown: false,
        }
    }
}

impl State {
    pub fn page(&self) -> Page {
        self.page
    }

    pub fn strip(&self) -> f32 {
        self.strip.value
    }

    pub fn slide(&self) -> f32 {
        self.slide.value
    }

    /// Advance the springs; true while any still moves.
    pub fn step(&mut self, dt: f32) -> bool {
        self.slide.step(dt) | self.strip.step(dt) | self.highlight.step(dt)
    }

    /// The notch opened, on `page`.
    pub fn opened(&mut self, page: Page) {
        self.page = page;
        self.highlight = resting(page);
        self.slide = Spring::new(0.0, SpringConfig::ISLAND);
    }

    pub fn show_capsule(&mut self, shown: bool) {
        self.strip.set_target(if shown { STRIP } else { 0.0 });
    }

    /// The notch has left the screen, and the capsule with it.
    pub fn put_away(&mut self) {
        self.strip = Spring::new(0.0, SpringConfig::ISLAND);
        self.highlight = resting(self.page);
        self.shown = false;
    }

    /// The pointer holds the highlight.
    pub fn is_held(&self) -> bool {
        self.highlight.is_held()
    }

    /// The drop of glass the highlight is now, unless it is solid.
    pub fn held(&self) -> Option<Held> {
        let Drawn {
            at,
            glass,
            width,
            height,
        } = self.highlight.drawn();
        (glass > 0.0).then_some(Held {
            centre: 1.0 + INSET + SEGMENT / 2.0 + TRAVEL * at,
            width: SEGMENT * (1.0 + (width - 1.0) * WIDENS),
            height: INNER.1 * height,
            melted: glass,
        })
    }
}

/// How far along the capsule `page`'s highlight is, 0 to 1.
fn place(page: Page) -> f32 {
    page.index() as f32 / (Page::ALL.len() - 1) as f32
}

fn resting(page: Page) -> Knob {
    Knob::new(place(page), TRAVEL, SEGMENT)
}

impl Island {
    pub(crate) fn turn_to(&mut self, page: Page, cx: &mut Context<Self>) {
        let from = self.pager.page;
        if page == from {
            return;
        }
        log(&format!("page {page:?}"));
        self.pager.page = page;
        self.page_shown(page, cx);
        // The new page comes in from the side it lies on.
        self.pager.slide.value = (page.index() as f32 - from.index() as f32) * SEGMENT;
        self.pager.slide.velocity = 0.0;
        self.pager.highlight.release(place(page));
        self.retarget();
        cx.notify();
    }

    /// A sideways swipe turns the page, once the chips under the cursor can scroll no further. The
    /// Kits page's strip keeps the swipes that turn its own pages.
    pub(crate) fn on_scroll(
        &mut self,
        event: &ScrollEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.mode != Mode::Open {
            return;
        }
        let delta = event
            .delta
            .pixel_delta(window.line_height(), window.viewport_size());
        let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
        let strip = match self.pager.page {
            Page::Ledge => Some(&self.pager.chips),
            Page::Home | Page::Kits | Page::Settings => None,
        };
        if let Some(strip) = strip
            && strip.bounds().contains(&event.position)
        {
            // The strip has already moved by this scroll: look at where it was.
            let before = f32::from(strip.offset().x) - dx;
            let end = -f32::from(strip.max_offset().x);
            let room = if dx < 0.0 { before - end } else { -before };
            if room > 0.5 {
                return;
            }
        }
        let turn = self.pager.swipe.scroll(dx, dy, Instant::now());
        if let Some(step) = turn
            && let Some(page) = self.pager.page.step(step)
        {
            self.turn_to(page, cx);
        }
    }

    /// Something of the notch's is held or has its menu up: it stays open wherever the pointer goes.
    pub(crate) fn is_in_hand(&self) -> bool {
        self.drag_out || self.chip_menu || self.pager.highlight.is_held()
    }

    /// The pointer let go of the highlight: dragged, it turns to the page it is nearest.
    fn let_go_of_highlight(&mut self, cx: &mut Context<Self>) {
        let highlight = &mut self.pager.highlight;
        if !highlight.is_held() {
            return;
        }
        let nearest = (highlight.place() * (Page::ALL.len() - 1) as f32).round() as usize;
        let dragged = highlight.was_dragged();
        highlight.release(place(self.pager.page));
        if dragged && let Some(&page) = Page::ALL.get(nearest) {
            self.turn_to(page, cx);
        }
        // The notch stayed open for it wherever the pointer went: look again whether to fold.
        self.schedule_collapse(COLLAPSE_AFTER_LEAVE, cx);
        cx.notify();
    }

    /// The capsule's buttons, while it shows, with a highlight under the page that is up. Held, it
    /// is a drop of glass over them that can be dragged to another page.
    pub(crate) fn capsule(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.pager.strip() < 0.5 {
            return None;
        }
        let held = self.frame.held();
        let solid = 1.0 - held.map_or(0.0, |held| held.melted);
        let left = match held {
            Some(held) => held.centre - 1.0 - SEGMENT / 2.0,
            None => INSET + TRAVEL * place(self.pager.page),
        };
        let highlight = (solid > 0.0).then(|| {
            div()
                .absolute()
                .top(px(INSET))
                .left(px(left))
                .w(px(SEGMENT))
                .h(px(INNER.1))
                .rounded_full()
                .bg(rgba(ACTIVE))
                .opacity(solid)
        });
        let buttons = Page::ALL.map(|page| {
            let color = if page == self.pager.page && held.is_none() {
                rgb(0xffffff)
            } else {
                rgba(DIM)
            };
            self.segment(page, color)
                .id(("page", page.index()))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                        cx.stop_propagation();
                        let x = event.position.x.into();
                        this.pager.highlight.press(x, Some(place(page)));
                        cx.notify();
                    }),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    cx.stop_propagation();
                    if this.pager.highlight.was_dragged() {
                        return;
                    }
                    if page == Page::Kits && this.pager.page == page {
                        if this.kits.stage().is_some() {
                            this.update_kits(cx, |kits, _, cx| kits.unstage(cx));
                        } else if !config::get().no_kits {
                            let editing = this.kits.editing();
                            this.update_kits(cx, |kits, _, _| kits.set_editing(!editing));
                        }
                        return;
                    }
                    this.turn_to(page, cx);
                }))
        });
        Some(
            div()
                .id("capsule")
                .relative()
                .size_full()
                // Its buttons show over the second half of its way out, so a fold doesn't
                // carry them up into the shrinking notch.
                .opacity((self.pager.strip() / STRIP * 2.0 - 1.0).clamp(0.0, 1.0))
                .flex()
                .flex_row()
                .items_center()
                .px(px(INSET))
                .children(highlight)
                .children(buttons)
                .children(held.map(|held| self.drop(held)))
                .when(self.pager.is_held(), |capsule| {
                    let (dragged, ended) = (cx.entity(), cx.entity());
                    capsule.child(pointer(
                        move |x, _, cx| {
                            dragged.update(cx, |this, cx| {
                                this.pager.highlight.drag(x.into());
                                cx.notify();
                            });
                        },
                        move |_, cx| ended.update(cx, |this, cx| this.let_go_of_highlight(cx)),
                    ))
                })
                .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                    this.on_scroll(event, window, cx);
                }))
                .into_any_element(),
        )
    }

    /// The drop over the capsule, and what is under it lit up.
    fn drop(&self, held: Held) -> Div {
        // From inside the capsule's 1 px edge.
        let left = held.centre - 1.0 - held.width / 2.0;
        let top = (CAPSULE.1 - held.height) / 2.0 - 1.0;
        let lit = Page::ALL.map(|page| self.segment(page, rgb(0xffffff)));
        div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(held.width))
            .h(px(held.height))
            .child(
                div().absolute().size_full().overflow_hidden().child(
                    div()
                        .absolute()
                        .left(px(INSET - left))
                        .top(px(-top))
                        .w(px(INNER.0))
                        .h(px(CAPSULE.1 - 2.0))
                        .flex()
                        .flex_row()
                        .children(lit),
                ),
            )
            // The icons stay sharp under frosted glass: it blurs only what is behind them.
            .child(
                (Glass::default().tint(rgba(sheen::LENS)).squeeze(SQUEEZE))
                    .opacity(sheen::fade_in(held.melted)),
            )
    }

    /// What `page`'s button shows, in `color`: its icon, and the ledge's count beside its own.
    fn segment(&self, page: Page, color: Rgba) -> Div {
        // The Kits button, with its page up, is Edit; while editing it is Done. Over a kit's
        // stage it puts the stage away.
        let done = page == Page::Kits
            && self.pager.page == page
            && self.kits.editing()
            && self.kits.stage().is_none();
        let count = self.ledge.len();
        let (glyph, badge) = match page {
            Page::Home => (Icon::Home, None),
            Page::Ledge => (Icon::Tray, (count > 0).then(|| count.to_string())),
            Page::Kits => (Icon::Kits, None),
            Page::Settings => (Icon::Settings, None),
        };
        let word = |size, word: String| {
            div()
                .text_size(px(size))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(word)
        };
        div()
            .w(px(SEGMENT))
            .h_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(4.0))
            .map(|segment| match done {
                true => segment.child(word(11.0, "Done".into())),
                false => segment.child(icon(glyph, 16.0, color)),
            })
            .children(badge.map(|badge| word(12.0, badge)))
    }
}
