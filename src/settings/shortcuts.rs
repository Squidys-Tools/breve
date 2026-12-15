//! The shortcuts the settings page records: Quick convert's and the launcher's. One recorder
//! listens at a time; a combination the other feature already has is refused rather than saved.

use gpui::{Context, Div, Stateful};

use super::controls::{button, pressable};
use super::page::{Effect, State};
use crate::os::hotkey::Slot;
use crate::{Island, launcher, os, quick_convert};
use model::hotkey::{DEFAULT, Heard, Hotkey, LAUNCHER_DEFAULT, Recorded, Refused};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Problem {
    Refused(Refused),
    Conflict(&'static str),
}

impl Problem {
    fn message(self) -> &'static str {
        match self {
            Problem::Refused(refused) => refused.message(),
            Problem::Conflict(message) => message,
        }
    }
}

pub(super) struct Shortcuts {
    quick_convert: Hotkey,
    launcher: Hotkey,
    recording: Option<Slot>,
    problem: Option<(Slot, Problem)>,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            quick_convert: DEFAULT,
            launcher: LAUNCHER_DEFAULT,
            recording: None,
            problem: None,
        }
    }
}

impl Shortcuts {
    fn reload(&mut self) {
        self.quick_convert = quick_convert::shortcut();
        self.launcher = launcher::shortcut();
        self.problem = None;
    }

    fn shortcut(&self, slot: Slot) -> Hotkey {
        match slot {
            Slot::QuickConvert => self.quick_convert,
            Slot::Launcher => self.launcher,
        }
    }

    fn other(&self, slot: Slot) -> Hotkey {
        match slot {
            Slot::QuickConvert => self.launcher,
            Slot::Launcher => self.quick_convert,
        }
    }

    fn set(&mut self, slot: Slot, hotkey: Hotkey) -> crate::os::Result<()> {
        match slot {
            Slot::QuickConvert => quick_convert::set_shortcut(hotkey)?,
            Slot::Launcher => launcher::set_shortcut(hotkey)?,
        }
        match slot {
            Slot::QuickConvert => self.quick_convert = hotkey,
            Slot::Launcher => self.launcher = hotkey,
        }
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
        if hotkey == self.other(slot) {
            let message = conflict(slot, hotkey, self.quick_convert, self.launcher);
            self.problem = message.map(|message| (slot, Problem::Conflict(message)));
            return;
        }
        if let Err(err) = self.set(slot, hotkey) {
            let feature = match slot {
                Slot::QuickConvert => "Quick convert's",
                Slot::Launcher => "the launcher's",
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
        if let Some((at, Problem::Conflict(message))) = self.problem
            && at == slot
        {
            return message;
        }
        if on && taken(slot) {
            return "Another app has this shortcut";
        }
        match slot {
            Slot::QuickConvert => "A ring of conversions for Explorer's files",
            Slot::Launcher if cfg!(not(windows)) => "Change its keys in your desktop's settings",
            Slot::Launcher => "Open apps and Breve's commands",
        }
    }
}

fn taken(slot: Slot) -> bool {
    match slot {
        Slot::QuickConvert => quick_convert::taken(),
        Slot::Launcher => launcher::taken(),
    }
}

fn conflict(
    slot: Slot,
    hotkey: Hotkey,
    quick_convert: Hotkey,
    launcher: Hotkey,
) -> Option<&'static str> {
    let (other, message) = match slot {
        Slot::QuickConvert => (launcher, "The app launcher has this shortcut"),
        Slot::Launcher => (quick_convert, "Quick convert has this shortcut"),
    };
    (hotkey == other).then_some(message)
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

    #[test]
    fn a_shortcut_the_other_feature_has_is_refused() {
        let quick = Hotkey::parse("Alt+F").unwrap();
        let launcher = Hotkey::parse("Alt+Space").unwrap();
        assert_eq!(
            conflict(Slot::Launcher, quick, quick, launcher),
            Some("Quick convert has this shortcut")
        );
        assert_eq!(
            conflict(Slot::QuickConvert, launcher, quick, launcher),
            Some("The app launcher has this shortcut")
        );
        assert_eq!(conflict(Slot::Launcher, launcher, quick, launcher), None);
        assert_eq!(conflict(Slot::QuickConvert, quick, quick, launcher), None);
    }

    #[test]
    fn a_conflict_stays_visible_after_recording_ends() {
        let quick = Hotkey::parse("Alt+F").unwrap();
        let launcher = Hotkey::parse("Alt+Space").unwrap();
        let mut shortcuts = Shortcuts {
            quick_convert: quick,
            launcher,
            recording: Some(Slot::Launcher),
            problem: None,
        };
        shortcuts.heard(Heard {
            keep: true,
            refused: None,
            recorded: Some(Recorded::Hotkey(quick)),
        });
        assert!(!shortcuts.recording(Slot::Launcher));
        assert_eq!(
            shortcuts.line(Slot::Launcher, true),
            "Quick convert has this shortcut"
        );
    }
}
