//! The shortcuts the settings page records: Quick convert's, and those of the kits that have one
//! (the launcher's, the emoji picker's, Magnify's, Copy text's), and the sound switcher's. One
//! recorder listens at a time; a combination another feature already has is refused rather than saved.

use gpui::{Context, Div, SharedString, Stateful};

use super::controls::{button, pressable};
use super::page::{Effect, State};
use crate::kit_shortcut::{self, SLOTS, has_it};
use crate::os::hotkey::Slot;
use crate::{Island, launcher, os, quick_convert};
use model::hotkey::{
    COPY_TEXT_DEFAULT, DEFAULT, EMOJI_DEFAULT, Heard, Hotkey, LAUNCHER_DEFAULT, MAGNIFY_DEFAULT,
    Recorded, Refused, SOUND_DEFAULT,
};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Problem {
    Refused(Refused),
    Conflict(Slot),
    /// The launcher's entry of this name has it.
    Entry(String),
}

impl Problem {
    fn message(&self) -> SharedString {
        match self {
            Problem::Refused(refused) => refused.message().into(),
            Problem::Conflict(slot) => has_it(*slot).into(),
            Problem::Entry(name) => format!("{name} has this shortcut").into(),
        }
    }
}

fn at(slot: Slot) -> usize {
    match slot {
        Slot::QuickConvert => 0,
        Slot::Launcher => 1,
        Slot::Emoji => 2,
        Slot::Magnify => 3,
        Slot::CopyText => 4,
        Slot::Sound => 5,
    }
}

pub(super) struct Shortcuts {
    /// Each slot's shortcut, in [`SLOTS`] order.
    keys: [Hotkey; 6],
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
                SOUND_DEFAULT,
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
        if let Some(name) = launcher::shortcuts::entry_with(hotkey) {
            self.problem = Some((slot, Problem::Entry(name)));
            return;
        }
        if let Err(err) = self.set(slot, hotkey) {
            let feature = match slot {
                Slot::QuickConvert => "Quick convert's",
                Slot::Launcher => "the launcher's",
                Slot::Emoji => "the emoji picker's",
                Slot::Magnify => "Magnify's",
                Slot::CopyText => "Copy text's",
                Slot::Sound => "the sound switcher's",
            };
            eprintln!("breve: could not change {feature} shortcut: {err}");
        }
    }

    fn line(&self, slot: Slot, on: bool) -> SharedString {
        let problem = (self.problem.as_ref())
            .filter(|(at, _)| *at == slot)
            .map(|(_, problem)| problem);
        if self.recording(slot) {
            return match problem {
                Some(problem) => problem.message(),
                None => "Press the new shortcut, or Esc".into(),
            };
        }
        if let Some(problem @ (Problem::Conflict(_) | Problem::Entry(_))) = problem {
            return problem.message();
        }
        if on && taken(slot) {
            return "Another app has this shortcut".into();
        }
        let line = match slot {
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
            Slot::Sound if cfg!(not(windows)) => "Change its keys in your desktop's settings",
            Slot::Sound => "Hold, tap to choose, let go to switch",
        };
        line.into()
    }
}

fn taken(slot: Slot) -> bool {
    match kit_shortcut::of(slot) {
        Some(shortcut) => shortcut.taken(),
        None => quick_convert::taken(),
    }
}

impl State {
    /// What the recording heard: a press it refused, or how it ended. The launcher records with it
    /// too, and hears its own.
    pub fn heard(&mut self, heard: Heard, cx: &mut Context<Island>) -> Option<Effect> {
        if launcher::heard(heard, cx) {
            return None;
        }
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
            Slot::Sound => "sound-shortcut",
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

    pub(super) fn shortcut_line(&self, slot: Slot, on: bool) -> SharedString {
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
