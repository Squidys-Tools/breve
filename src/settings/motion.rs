//! The Motion section: the notch's close to try out, at several speeds (`island::trial`). A button
//! plays it on what it names, then comes back here.

use gpui::{Context, Div, div, prelude::*, px};

use super::controls::{LINE, PAD_Y, button, row, segments};
use super::page::{Effect, State};
use crate::Island;
use crate::island::trial::{self, Capsule, Choice, Close, MILLIS_CHOICES, SLOWER_CHOICES, Show};

/// Five of the page's rows.
pub(super) const HEIGHT: f32 = 5.0 * LINE + 2.0 * PAD_Y;

impl State {
    pub(super) fn motion(&self, cx: &mut Context<Island>) -> Div {
        fn choose(_: &mut State, choice: Choice) -> Option<Effect> {
            Some(Effect::Motion(choice))
        }
        let close = [(Close::Slide, "Slides up"), (Close::Shrink, "Shrinks")]
            .map(|(close, label)| (Choice::Close(close), label.into()));
        let capsule = [
            (Capsule::Tucks, "Tucks in"),
            (Capsule::Rides, "Rides along"),
        ]
        .map(|(capsule, label)| (Choice::Capsule(capsule), label.into()));
        let time = MILLIS_CHOICES.map(|ms| (Choice::Millis(ms), format!("{ms} ms").into()));
        let speed = SLOWER_CHOICES.map(|times| {
            let label = match times {
                1 => "Full".into(),
                times => format!("1/{times}").into(),
            };
            (Choice::Slower(times), label)
        });
        let plays = Show::ALL.map(|show| {
            button(show.label(), show.label(), false).on_click(cx.listener(
                move |island, _, _, cx| {
                    cx.stop_propagation();
                    island.update_settings(cx, |_, _| Some(Effect::Motion(Choice::Play(show))));
                },
            ))
        });
        div().flex().flex_col().children([
            row(
                "Closing",
                "Shrinks is the close from before",
                segments(
                    "motion-close",
                    close,
                    Choice::Close(trial::close()),
                    cx,
                    choose,
                ),
            ),
            row(
                "Time",
                "Small drops take 0.7 of it",
                segments(
                    "motion-time",
                    time,
                    Choice::Millis(trial::millis()),
                    cx,
                    choose,
                ),
            ),
            row(
                "Pill",
                "The page buttons under the notch",
                segments(
                    "motion-capsule",
                    capsule,
                    Choice::Capsule(trial::capsule()),
                    cx,
                    choose,
                ),
            ),
            row(
                "Speed",
                "Slows every close until you set it back",
                segments(
                    "motion-speed",
                    speed,
                    Choice::Slower(trial::slower()),
                    cx,
                    choose,
                ),
            ),
            row(
                "Play",
                "Watch",
                div().flex().flex_none().gap(px(4.0)).children(plays),
            ),
        ])
    }
}
