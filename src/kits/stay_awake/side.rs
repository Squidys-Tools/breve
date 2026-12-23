//! Beside the mug: the wheel of lengths while off, and the countdown with its buttons while on.
//! The two sit on top of each other while the card changes, the chosen length growing into the
//! countdown as the wheel fades and spreads.

use std::time::Instant;

use gpui::{
    AnyElement, Context, Div, FontWeight, ScrollEvent, Stateful, div, prelude::*, px, rgb, rgba,
    size,
};

use super::{GREEN, ORANGE, Press, State, WHITE, frames};
use crate::Island;
use crate::icons::{self, Icon};
use crate::kits::pressable;
use crate::kits::{CARD, Effect};
use model::stay_awake::{Awake, Length, TURN, Turning};

/// A wheel row's height: five fill the card.
const ROW: f32 = CARD / 5.0;
/// A scroll notch in pixels, reading a line as eight: Windows scrolls three lines a notch.
const NOTCH: f32 = 24.0;
/// The countdown, buttons and all, sits this far above the wheel's middle row.
const RISE: f32 = 13.5;

/// The lengths around the chosen one, on a wheel: the nearer a row is to the middle, the larger
/// and brighter. A click on a row turns the wheel to it, and so does scrolling; after a turn the
/// rows ease into place. `gone` runs from 0, the wheel, to 1, the countdown in its place.
pub(super) fn wheel(
    chosen: Length,
    turning: &Turning,
    gone: f32,
    now: Instant,
    cx: &mut Context<Island>,
) -> Stateful<Div> {
    let offset = turning.offset(now);
    let middle = CARD / 2.0;
    let rows = (-3..=3).filter_map(|by: i32| {
        let length = chosen.step(by)?;
        let away = (by as f32 + offset).abs();
        let (size, alpha) = if away < 1.0 {
            (16.0 - 4.0 * away, 1.0 - 0.6 * away)
        } else if away < 2.0 {
            (12.0 - 1.5 * (away - 1.0), 0.4 - 0.22 * (away - 1.0))
        } else {
            (10.5, (0.18 * (3.0 - away)).max(0.0))
        };
        let (size, spread) = match by {
            0 => (size + 8.0 * gone, -RISE * gone),
            by => (size, by as f32 * 0.6 * gone * ROW),
        };
        let row = div()
            .id(("stay-awake-length", (by + 3) as usize))
            .absolute()
            .left_0()
            .w_full()
            .top(px(middle + (by as f32 + offset - 0.5) * ROW + spread))
            .h(px(ROW))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(size))
            .font_weight(if away < 0.5 {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::NORMAL
            })
            .text_color(rgba(0xffffff00 | (alpha * 255.0) as u32))
            .child(length.label());
        Some(match by {
            0 => row,
            by => pressable(row, Press::Step(by), cx, State::press),
        })
    });
    div()
        .id("stay-awake-wheel")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .overflow_hidden()
        .opacity(1.0 - gone)
        .children(rows)
        .children(
            turning
                .moving(now)
                .map(|turn| frames("stay-awake-turn", turn, TURN)),
        )
        .on_scroll(cx.listener(|this, event: &ScrollEvent, _window, cx| {
            cx.stop_propagation();
            let page = size(px(NOTCH), px(NOTCH));
            let notches = f32::from(event.delta.pixel_delta(px(8.0), page).y) / NOTCH;
            this.update_kit(cx, |stay: &mut State, _, cx| {
                let by = stay.wheel.scroll(notches);
                if by != 0 {
                    stay.press(Press::Step(by), cx);
                }
                None::<Effect>
            });
        }))
}

/// The time left, or ∞ while on until switched off, and under it Pause or Resume, and Stop.
/// `shown` runs from 0, still the wheel, to 1, the countdown in place.
pub(super) fn countdown(
    awake: Awake,
    left: Option<String>,
    shown: f32,
    cx: &mut Context<Island>,
) -> AnyElement {
    let (text, size) = match left {
        Some(left) if left.len() > 5 => (left, 22.0),
        Some(left) => (left, 24.0),
        None => ("∞".to_owned(), 30.0),
    };
    let (hold, colour) = match awake {
        Awake::On { ends: Some(_) } => (
            Some(capsule(
                "stay-awake-pause",
                Icon::Pause,
                ORANGE,
                Press::Pause,
                cx,
            )),
            0xffffffff,
        ),
        Awake::Paused { .. } => (
            Some(capsule(
                "stay-awake-resume",
                Icon::Play,
                GREEN,
                Press::Resume,
                cx,
            )),
            0xffffff73,
        ),
        Awake::On { ends: None } | Awake::Off => (None, 0xffffffff),
    };
    div()
        .absolute()
        .left_0()
        .top(px(RISE * (1.0 - shown)))
        .size_full()
        .opacity(shown)
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(5.0))
        .child(
            div()
                .text_size(px(size))
                .line_height(px(size + 4.0))
                .font_weight(FontWeight::LIGHT)
                .text_color(rgba(colour))
                .child(text),
        )
        .child(div().flex().gap(px(4.0)).children(hold).child(capsule(
            "stay-awake-stop",
            Icon::Stop,
            WHITE,
            Press::Stop,
            cx,
        )))
        .into_any_element()
}

/// A small round-ended button: `icon` in `colour` on a tint of it, or white on grey.
fn capsule(
    id: &'static str,
    icon: Icon,
    colour: u32,
    press: Press,
    cx: &mut Context<Island>,
) -> Stateful<Div> {
    let tint = match colour {
        WHITE => 0x7878803d,
        colour => colour << 8 | 0x33,
    };
    let button = div()
        .id(id)
        .h(px(22.0))
        .w(px(30.0))
        .rounded_full()
        .bg(rgba(tint))
        .flex()
        .items_center()
        .justify_center()
        .child(icons::icon(icon, 10.0, rgb(colour)));
    pressable(button, press, cx, State::press)
}
