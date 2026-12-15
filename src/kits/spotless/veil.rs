//! What covers a display while Spotless has the keyboard: black, or the screen dimmed, with the time
//! left and how to leave. It is a window of its own per display (`crate::veil`); the kit tells it
//! about Escapes through `updates`, and it closes when the kit drops that channel's sender.

use std::time::{Duration, Instant};

use gpui::{
    Context, FocusHandle, FontWeight, KeyDownEvent, Render, Window, div, prelude::*, px, rgb, rgba,
};

use crate::booking::Booking;
use crate::icons::{self, Icon};
use model::focus::clock;
use model::spotless::{ESCAPES, PATIENCE};

/// What the kit tells a veil.
pub(super) enum Update {
    /// An Escape was pressed, and this many more finish the run.
    Escape(u8),
}

pub(super) struct Veil {
    black: bool,
    ends: Instant,
    /// The Escapes still to press, while the run they were counted in lasts.
    hint: Option<(u8, Instant)>,
    focus: FocusHandle,
    /// Escapes pressed in this window: on Wayland the veil is where the keys arrive.
    escapes: async_channel::Sender<()>,
    ticking: Booking,
}

impl Veil {
    pub(super) fn new(
        black: bool,
        ends: Instant,
        escapes: async_channel::Sender<()>,
        updates: async_channel::Receiver<Update>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(Update::Escape(left)) = updates.recv().await {
                let heard = this.update(cx, |veil, cx| {
                    veil.hint = Some((left, Instant::now()));
                    cx.notify();
                });
                if heard.is_err() {
                    return;
                }
            }
            // The kit let go of it: the wipe is over.
            this.update_in(cx, |_, window, _| window.remove_window())
                .ok();
        })
        .detach();
        Veil {
            black,
            ends,
            hint: None,
            focus,
            escapes,
            ticking: Booking::default(),
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, _: &mut Context<Self>) {
        if event.keystroke.key == "escape" && !event.is_held {
            self.escapes.try_send(()).ok();
        }
    }
}

impl Render for Veil {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let left = self.ends.saturating_duration_since(now);
        // The clock's next second, and the moment the hint stops being true.
        let lapse = (self.hint).map(|(_, at)| (at + PATIENCE).saturating_duration_since(now));
        let after = match lapse {
            Some(lapse) if !lapse.is_zero() => lapse.min(next_second(left)),
            Some(_) | None => next_second(left),
        };
        if !left.is_zero() {
            self.ticking.book(after, cx, |_, cx| cx.notify());
        }
        let line = match self.hint {
            Some((more, at)) if now.saturating_duration_since(at) <= PATIENCE => {
                format!("{more} more")
            }
            Some(_) | None => format!("Press Esc {ESCAPES} times to unlock"),
        };
        let veil = div()
            .id("spotless-veil")
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .bg(if self.black {
                rgb(0x000000)
            } else {
                rgba(0x000000a6)
            })
            .flex()
            .items_center()
            .justify_center();
        let card = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .text_color(rgba(0xffffffd9))
            .child(icons::icon(Icon::Lock, 28.0, rgba(0xffffffd9)))
            .child(
                div()
                    .text_size(px(44.0))
                    .line_height(px(50.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(clock(left)),
            )
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(rgba(0xffffff80))
                    .child("Keyboard locked"),
            )
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(rgba(0xffffff80))
                    .child(line),
            );
        veil.child(card)
    }
}

/// How long until `left` reads a new second.
fn next_second(left: Duration) -> Duration {
    let into = Duration::from_nanos(u64::from(left.subsec_nanos()));
    if into.is_zero() {
        Duration::from_secs(1)
    } else {
        into
    }
}
