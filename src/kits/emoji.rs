//! The Emoji picker kit, after Droppy's: its shortcut (Alt+Shift+E unless changed) opens the
//! launcher on its emoji page, and the launcher lists "Emojis" while it is on. It has no card;
//! its options are the skin tone and the grid's columns. The page is `launcher::emoji`.

use gpui::{Context, Task};

use super::Kit;
use crate::Island;
use crate::launcher::{emoji, palette};
use model::kit_options::{Kind, Opt, Values};

/// The tones in `model::emoji::Tone::ALL`'s order; a choice is saved by its label.
pub(super) const OPTIONS: &[Opt] = &[
    Opt {
        key: "tone",
        label: "Skin tone",
        line: "For the emoji that come in tones",
        kind: Kind::Choice {
            choices: &[
                "Yellow",
                "Light",
                "Medium-light",
                "Medium",
                "Medium-dark",
                "Dark",
            ],
            chosen: 0,
        },
    },
    Opt {
        key: "columns",
        label: "Columns",
        line: "Fewer for larger emoji",
        kind: Kind::Choice {
            choices: &["6", "7", "8", "9", "10"],
            chosen: 2,
        },
    },
];

#[derive(Default)]
pub struct State {
    listening: Option<Task<()>>,
}

impl State {
    fn start(&mut self, cx: &mut Context<Island>) {
        let presses = emoji::SHORTCUT.activate();
        let task = cx.spawn(async move |_, cx| {
            while let Ok(previous) = presses.recv().await {
                cx.update(|cx| palette::toggle_page(cx, previous, true));
            }
        });
        self.listening = Some(task);
    }
}

impl Kit for State {
    fn launched(&mut self, cx: &mut Context<Island>) {
        self.start(cx);
    }

    fn switched_on(&mut self, cx: &mut Context<Island>) {
        self.start(cx);
    }

    fn switched_off(&mut self, _cx: &mut Context<Island>) {
        emoji::SHORTCUT.deactivate();
        self.listening = None;
    }

    fn configure(&mut self, values: &Values) {
        emoji::configure(values.get("tone"), 6 + values.get("columns"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::emoji::Tone;

    #[test]
    fn the_tone_choices_are_the_tones_in_order() {
        let Kind::Choice { choices, .. } = OPTIONS[0].kind else {
            panic!("the tone is a choice");
        };
        let labels: Vec<&str> = Tone::ALL.iter().map(|tone| tone.label()).collect();
        assert_eq!(choices, labels.as_slice());
    }
}
