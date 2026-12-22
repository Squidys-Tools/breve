//! The shortcuts the settings page records: Quick convert's, and those of the kits that have one
//! (the launcher's, the emoji picker's, Magnify's, Copy text's). One recorder listens at a time; a combination
//! another feature already has is refused rather than saved.

use gpui::{Context, Div, Stateful};

use super::controls::{button, pressable};
use super::page::{Effect, State};
use crate::os::hotkey::Slot;
use crate::{Island, kit_shortcut, os, quick_convert};
use model::hotkey::{
    COPY_TEXT_DEFAULT, DEFAULT, EMOJI_DEFAULT, Heard, Hotkey, LAUNCHER_DEFAULT, MAGNIFY_DEFAULT,
    Recorded, Refused,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Problem {
    Refused(Refused),
    Conflict(Slot),
}

impl Problem {
    fn message(self) -> &'static str {
        match self {
            Problem::Refused(refused) => refused.message(),
            Problem::Conflict(slot) => has_it(slot),
        }
    }
}

/// What is said of the feature that already has a shortcut.
fn has_it(slot: Slot) -> &'static str {
    match slot {
        Slot::QuickConvert => "Quick convert has this shortcut",
        Slot::Launcher => "The app launcher has this shortcut",
        Slot::Emoji => "The emoji picker has this shortcut",
        Slot::Magnify => "Magnify has this shortcut",
        Slot::CopyText => "Copy text has this shortcut",
    }
}

const SLOTS: [Slot; 5] = [
    Slot::QuickConvert,
    Slot::Launcher,
    Slot::Emoji,
    Slot::Magnify,
    Slot::CopyText,
];

fn at(slot: Slot) -> usize {
    match slot {
        Slot::QuickConvert => 0,
        Slot::Launcher => 1,
        Slot::Emoji => 2,
        Slot::Magnify => 3,
        Slot::CopyText => 4,
    }
}

pub(super) struct Shortcuts {
    /// Each slot's shortcut, in [`SLOTS`] order.
    keys: [Hotkey; 5],
    recording: Option<Slot>,
    problem: Option<(Slot, Problem)>,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            keys: [
                DEFAULT,
                LAUNCHER_DEFAULT,
                EMOJI_DEFAULT,
                MAGNIFY_DEFAULT,
                COPY_TEXT_DEFAULT,
            ],
            recording: None,
            problem: None,
        }
    }
}

impl Shortcuts {
    fn reload(&mut self) {
        self.keys = SLOTS.map(|slot| match kit_shortcut::of(slot) {
            Some(shortcut) => shortcut.get(),
            None => quick_convert::shortcut(),
        });
        self.problem = None;
    }

    fn shortcut(&self, slot: Slot) -> Hotkey {
        self.keys[at(slot)]
    }

    /// The feature that has `hotkey` already, if it isn't `slot` itself.
    fn held_by(&self, slot: Slot, hotkey: Hotkey) -> Option<Slot> {
        (SLOTS.into_iter()).find(|other| *other != slot && self.shortcut(*other) == hotkey)
    }

    fn set(&mut self, slot: Slot, hotkey: Hotkey) -> crate::os::Result<()> {
        match kit_shortcut::of(slot) {
            Some(shortcut) => shortcut.set(hotkey)?,
            None => quick_convert::set_shortcut(hotkey)?,
        }
        self.keys[at(slot)] = hotkey;
        Ok(())
    }

    fn recording(&self, slot: Slot) -> bool {
        self.recording == Some(slot)
    }

    fn record(&mut self, slot: Slot) {
        self.recording = match self.recording {
            Some(current) if current == slot => None,
            Some(_) | None => Some(slot),
        };
        self.problem = None;
        os::hotkey::record(self.recording.is_some());
    }

    fn stop(&mut self) {
        if self.recording.take().is_some() {
            self.problem = None;
            os::hotkey::record(false);
        }
    }

    fn heard(&mut self, heard: Heard) {
        let Some(slot) = self.recording else {
            return;
        };
        self.problem = heard
            .refused
            .map(|refused| (slot, Problem::Refused(refused)));
        let Some(recorded) = heard.recorded else {
            return;
        };
        self.recording = None;
        let Recorded::Hotkey(hotkey) = recorded else {
            return;
        };
        if let Some(holder) = self.held_by(slot, hotkey) {
            self.problem = Some((slot, Problem::Conflict(holder)));
            return;
        }
        if let Err(err) = self.set(slot, hotkey) {
            let feature = match slot {
                Slot::QuickConvert => "Quick convert's",
                Slot::Launcher => "the launcher's",
                Slot::Emoji => "the emoji picker's",
                Slot::Magnify => "Magnify's",
                Slot::CopyText => "Copy text's",
            };
            eprintln!("breve: could not change {feature} shortcut: {err}");
        }
    }

    fn line(&self, slot: Slot, on: bool) -> &'static str {
        if self.recording(slot) {
            return match self.problem {
                Some((at, problem)) if at == slot => problem.message(),
                Some(_) | None => "Press the new shortcut, or Esc",
            };
        }
        if let Some((at, Problem::Conflict(holder))) = self.problem
            && at == slot
        {
            return has_it(holder);
        }
        if on && taken(slot) {
            return "Another app has this shortcut";
        }
        match slot {
            Slot::QuickConvert if cfg!(not(windows)) => "In the right-click menu",
            Slot::QuickConvert => "A ring of conversions for Explorer's files",
            Slot::Launcher if cfg!(not(windows)) => "Change its keys in your desktop's settings",
            Slot::Launcher => "Open apps and Breve's commands",
            Slot::Emoji if cfg!(not(windows)) => "Change its keys in your desktop's settings",
            Slot::Emoji => "Search emoji and type one where you were",
            Slot::Magnify if cfg!(not(windows)) => "Change its keys in your desktop's settings",
            Slot::Magnify => "A glass that magnifies what is under the pointer",
            Slot::CopyText if cfg!(not(windows)) => "Change its keys in your desktop's settings",
            Slot::CopyText => "Drag over the screen to copy its text",
        }
    }
}

fn taken(slot: Slot) -> bool {
    match kit_shortcut::of(slot) {
        Some(shortcut) => shortcut.taken(),
        None => quick_convert::taken(),
    }
}

impl State {
    /// What the recording heard: a press it refused, or how it ended.
    pub fn heard(&mut self, heard: Heard) -> Option<Effect> {
        self.shortcuts.heard(heard);
        Some(Effect::Redraw)
    }

    /// Leaving the page ends a recording, so the keys go back to the app in front.
    pub fn stop_recording(&mut self) {
        self.shortcuts.stop();
    }

    fn record_shortcut(&mut self, slot: Slot) -> Option<Effect> {
        self.shortcuts.record(slot);
        Some(Effect::Redraw)
    }

    /// A shortcut's button; a click records a new one.
    pub(super) fn shortcut_button(&self, slot: Slot, cx: &mut Context<Island>) -> Stateful<Div> {
        let label = match self.shortcuts.recording(slot) {
            true => "Press keys".into(),
            false => self.shortcuts.shortcut(slot).to_string(),
        };
        let id = match slot {
            Slot::QuickConvert => "quick-convert-shortcut",
            Slot::Launcher => "launcher-shortcut",
            Slot::Emoji => "emoji-shortcut",
            Slot::Magnify => "magnify-shortcut",
            Slot::CopyText => "copy-text-shortcut",
        };
        // Wayland gives no app the keys to record: the desktop's own settings change them.
        if cfg!(not(windows)) {
            return button(id, label, false);
        }
        let primary = self.shortcuts.recording(slot);
        pressable(button(id, label, primary), cx, move |state| {
            state.record_shortcut(slot)
        })
    }

    pub(super) fn shortcut_line(&self, slot: Slot, on: bool) -> &'static str {
        self.shortcuts.line(slot, on)
    }

    pub(super) fn reload_shortcuts(&mut self) {
        self.shortcuts.reload();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(text: &str) -> Hotkey {
        Hotkey::parse(text).unwrap()
    }

    #[test]
    fn a_shortcut_another_feature_has_is_refused_and_one_of_its_own_is_not() {
        let shortcuts = Shortcuts::default();
        assert_eq!(
            shortcuts.held_by(Slot::Launcher, keys("Alt+F")),
            Some(Slot::QuickConvert)
        );
        assert_eq!(
            shortcuts.held_by(Slot::QuickConvert, keys("Alt+Space")),
            Some(Slot::Launcher)
        );
        assert_eq!(
            shortcuts.held_by(Slot::Launcher, keys("Alt+Shift+M")),
            Some(Slot::Magnify)
        );
        assert_eq!(shortcuts.held_by(Slot::Launcher, keys("Alt+Space")), None);
        assert_eq!(
            shortcuts.held_by(Slot::Magnify, keys("Alt+Shift+E")),
            Some(Slot::Emoji)
        );
        assert_eq!(shortcuts.held_by(Slot::Magnify, keys("Alt+Shift+M")), None);
    }

    #[test]
    fn a_conflict_stays_visible_after_recording_ends() {
        let mut shortcuts = Shortcuts {
            recording: Some(Slot::Launcher),
            ..Shortcuts::default()
        };
        shortcuts.heard(Heard {
            keep: true,
            refused: None,
            recorded: Some(Recorded::Hotkey(keys("Alt+F"))),
        });
        assert!(!shortcuts.recording(Slot::Launcher));
        assert_eq!(
            shortcuts.line(Slot::Launcher, true),
            "Quick convert has this shortcut"
        );
    }
}
