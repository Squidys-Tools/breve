//! A global shortcut breve registers: modifiers and one key, saved as text ("Alt+F") and
//! recorded from what the user presses. Keys are Windows virtual-key codes.

use std::collections::BTreeSet;
use std::fmt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub mods: Mods,
    pub key: u32,
}

const SPACE: u32 = 0x20;
const F1: u32 = 0x70;
const F4: u32 = 0x73;
const F24: u32 = 0x87;
const ESCAPE: u32 = 0x1b;

/// Alt+F, which the user chose knowing it is the File menu's key in many apps.
pub const DEFAULT: Hotkey = Hotkey {
    mods: Mods {
        ctrl: false,
        alt: true,
        shift: false,
        win: false,
    },
    key: b'F' as u32,
};

/// Magnify's shortcut: Alt+Shift+M, a combination no app is likely to use.
pub const MAGNIFY_DEFAULT: Hotkey = Hotkey {
    mods: Mods {
        ctrl: false,
        alt: true,
        shift: true,
        win: false,
    },
    key: b'M' as u32,
};

/// The emoji picker's shortcut: Alt+Shift+E, beside Magnify's.
pub const EMOJI_DEFAULT: Hotkey = Hotkey {
    mods: Mods {
        ctrl: false,
        alt: true,
        shift: true,
        win: false,
    },
    key: b'E' as u32,
};

/// Copy text's shortcut: Alt+Shift+T, beside Magnify's.
pub const COPY_TEXT_DEFAULT: Hotkey = Hotkey {
    mods: Mods {
        ctrl: false,
        alt: true,
        shift: true,
        win: false,
    },
    key: b'T' as u32,
};

/// The launcher's shortcut until the user changes it.
pub const LAUNCHER_DEFAULT: Hotkey = Hotkey {
    mods: Mods {
        ctrl: false,
        alt: true,
        shift: false,
        win: false,
    },
    key: SPACE,
};

/// Why a combination can't be the shortcut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Shift alone, or nothing, would take a key from typing.
    NeedsModifier,
    /// Only letters, digits, Space and F1 to F24.
    Key,
    /// Alt+F4 closes windows, and Ctrl+Alt+V is the clipboard's.
    Reserved,
}

impl Refused {
    pub fn message(self) -> &'static str {
        match self {
            Refused::NeedsModifier => "Use Ctrl, Alt or Win with it",
            Refused::Key => "Use a letter, a digit, Space or F1 to F24",
            Refused::Reserved => "That one is taken by Windows or Breve",
        }
    }
}

fn key_name(key: u32) -> Option<String> {
    match key {
        0x30..=0x39 | 0x41..=0x5a => char::from_u32(key).map(String::from),
        SPACE => Some("Space".into()),
        F1..=F24 => Some(format!("F{}", key - F1 + 1)),
        _ => None,
    }
}

fn key_named(name: &str) -> Option<u32> {
    let upper = name.to_ascii_uppercase();
    if upper == "SPACE" {
        return Some(SPACE);
    }
    let mut chars = upper.chars();
    if let (Some(only), None) = (chars.next(), chars.next())
        && only.is_ascii_alphanumeric()
    {
        return Some(only as u32);
    }
    let number: u32 = upper.strip_prefix('F')?.parse().ok()?;
    (1..=24).contains(&number).then(|| F1 + number - 1)
}

impl Hotkey {
    /// What was pressed, if it can be the shortcut.
    pub fn pressed(mods: Mods, key: u32) -> Result<Hotkey, Refused> {
        key_name(key).ok_or(Refused::Key)?;
        if !(mods.ctrl || mods.alt || mods.win) {
            return Err(Refused::NeedsModifier);
        }
        let alt = Mods {
            alt: true,
            ..Mods::default()
        };
        let ctrl_alt = Mods { ctrl: true, ..alt };
        if (mods, key) == (alt, F4) || (mods, key) == (ctrl_alt, u32::from(b'V')) {
            return Err(Refused::Reserved);
        }
        Ok(Hotkey { mods, key })
    }

    /// What was typed into a window of breve's own, by the key's name there ("f", "f5", "space").
    pub fn typed(mods: Mods, key: &str) -> Result<Hotkey, Refused> {
        Hotkey::pressed(mods, key_named(key).ok_or(Refused::Key)?)
    }

    /// Back from its text, as [`fmt::Display`] writes it; any case, modifiers in any order.
    pub fn parse(text: &str) -> Option<Hotkey> {
        let mut mods = Mods::default();
        let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let key = key_named(parts.pop()?)?;
        for part in parts {
            let held = match part.to_ascii_lowercase().as_str() {
                "ctrl" => &mut mods.ctrl,
                "alt" => &mut mods.alt,
                "shift" => &mut mods.shift,
                "win" => &mut mods.win,
                _ => return None,
            };
            *held = true;
        }
        Hotkey::pressed(mods, key).ok()
    }
}

impl Hotkey {
    /// In the XDG shortcuts spelling the desktop portal takes: `LOGO+CTRL+ALT+SHIFT+space`.
    pub fn portal_trigger(self) -> String {
        let Mods {
            ctrl,
            alt,
            shift,
            win,
        } = self.mods;
        let mut trigger = String::new();
        for (held, name) in [
            (win, "LOGO"),
            (ctrl, "CTRL"),
            (alt, "ALT"),
            (shift, "SHIFT"),
        ] {
            if held {
                trigger.push_str(name);
                trigger.push('+');
            }
        }
        let key = match self.key {
            SPACE => "space".to_owned(),
            letter @ 0x41..=0x5a => char::from_u32(letter + 0x20)
                .map(String::from)
                .unwrap_or_default(),
            other => key_name(other).unwrap_or_default(),
        };
        trigger + &key
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Mods {
            ctrl,
            alt,
            shift,
            win,
        } = self.mods;
        for (held, name) in [(win, "Win"), (ctrl, "Ctrl"), (alt, "Alt"), (shift, "Shift")] {
            if held {
                write!(f, "{name}+")?;
            }
        }
        f.write_str(&key_name(self.key).unwrap_or_default())
    }
}

/// Which modifier a virtual key is, either side's or the generic code.
fn modifier(key: u32) -> Option<fn(&mut Mods) -> &mut bool> {
    match key {
        0x10 | 0xa0 | 0xa1 => Some(|m| &mut m.shift),
        0x11 | 0xa2 | 0xa3 => Some(|m| &mut m.ctrl),
        0x12 | 0xa4 | 0xa5 => Some(|m| &mut m.alt),
        0x5b | 0x5c => Some(|m| &mut m.win),
        _ => None,
    }
}

/// How a recording ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recorded {
    Hotkey(Hotkey),
    /// Escape, alone.
    Cancelled,
}

/// What the keyboard does while a shortcut is being recorded. Every key pressed is kept from the
/// app in front, and so is its release, so no app sees half a key; one already held when the
/// recording began is let go to the app as usual.
#[derive(Debug, Default)]
pub struct Recorder {
    held: Mods,
    /// Keys whose press was kept, until their release is.
    kept: BTreeSet<u32>,
    done: bool,
}

/// What the recorder made of a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heard {
    /// Keep the key from the app in front.
    pub keep: bool,
    pub refused: Option<Refused>,
    pub recorded: Option<Recorded>,
}

impl Recorder {
    pub fn key(&mut self, key: u32, down: bool) -> Heard {
        let mut heard = Heard {
            keep: false,
            refused: None,
            recorded: None,
        };
        if !down {
            heard.keep = self.kept.remove(&key);
            if let Some(held) = modifier(key) {
                *held(&mut self.held) = false;
            }
            return heard;
        }
        if self.done {
            // A kept key held down repeats its press; those stay kept until its release.
            heard.keep = self.kept.contains(&key);
            return heard;
        }
        heard.keep = true;
        self.kept.insert(key);
        if let Some(held) = modifier(key) {
            *held(&mut self.held) = true;
            return heard;
        }
        if key == ESCAPE && self.held == Mods::default() {
            self.done = true;
            heard.recorded = Some(Recorded::Cancelled);
            return heard;
        }
        match Hotkey::pressed(self.held, key) {
            Ok(hotkey) => {
                self.done = true;
                heard.recorded = Some(Recorded::Hotkey(hotkey));
            }
            Err(refused) => heard.refused = Some(refused),
        }
        heard
    }

    /// What it recorded can't be used: record another. The keys still down stay as they are.
    pub fn again(&mut self) {
        self.done = false;
    }

    /// Recorded, and every key it kept is up: the hook can go.
    pub fn finished(&self) -> bool {
        self.done && self.kept.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALT: u32 = 0xa4;
    const CTRL: u32 = 0xa2;
    const SHIFT: u32 = 0xa0;

    fn mods(ctrl: bool, alt: bool, shift: bool, win: bool) -> Mods {
        Mods {
            ctrl,
            alt,
            shift,
            win,
        }
    }

    fn keys(text: &str) -> Hotkey {
        Hotkey::parse(text).unwrap()
    }

    #[test]
    fn text_round_trips() {
        assert_eq!(DEFAULT.to_string(), "Alt+F");
        assert_eq!(LAUNCHER_DEFAULT.to_string(), "Alt+Space");
        assert_eq!(EMOJI_DEFAULT.to_string(), "Alt+Shift+E");
        for text in [
            "Alt+F",
            "Ctrl+Alt+F",
            "Win+Shift+S",
            "Ctrl+Shift+F12",
            "Alt+7",
            "Alt+Space",
        ] {
            let hotkey = Hotkey::parse(text).unwrap();
            assert_eq!(hotkey.to_string(), text);
        }
        assert_eq!(
            Hotkey::parse("shift + ctrl + f"),
            Hotkey::parse("Ctrl+Shift+F")
        );
        assert_eq!(Hotkey::parse("alt+f"), Some(DEFAULT));
        assert_eq!(Hotkey::parse("alt+space"), Some(LAUNCHER_DEFAULT));
        let portal = |text: &str| Hotkey::parse(text).map(Hotkey::portal_trigger);
        assert_eq!(LAUNCHER_DEFAULT.portal_trigger(), "ALT+space");
        assert_eq!(portal("Win+Shift+S").as_deref(), Some("LOGO+SHIFT+s"));
        assert_eq!(portal("Ctrl+Alt+F12").as_deref(), Some("CTRL+ALT+F12"));
        assert_eq!(portal("Alt+7").as_deref(), Some("ALT+7"));
    }

    #[test]
    fn bad_text_is_none() {
        for text in [
            "", "F", "Space", "Shift+F", "Alt+", "Alt+Tab", "Hyper+F", "Alt+F25", "Alt+F0",
            "Alt+F4", "Alt+FF",
        ] {
            assert_eq!(Hotkey::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_press_needs_a_modifier_and_a_plain_key() {
        let f = u32::from(b'F');
        assert_eq!(
            Hotkey::pressed(Mods::default(), f),
            Err(Refused::NeedsModifier)
        );
        assert_eq!(
            Hotkey::pressed(mods(false, false, true, false), f),
            Err(Refused::NeedsModifier)
        );
        assert_eq!(
            Hotkey::pressed(Mods::default(), SPACE),
            Err(Refused::NeedsModifier)
        );
        assert_eq!(
            Hotkey::pressed(mods(false, true, false, false), 0x09),
            Err(Refused::Key),
            "Alt+Tab"
        );
        assert_eq!(
            Hotkey::pressed(mods(false, true, false, false), F4),
            Err(Refused::Reserved)
        );
        assert_eq!(
            Hotkey::pressed(mods(true, true, false, false), u32::from(b'V')),
            Err(Refused::Reserved)
        );
        assert!(Hotkey::pressed(mods(true, true, false, false), F4).is_ok());
        assert!(Hotkey::pressed(mods(false, false, false, true), F24).is_ok());
    }

    #[test]
    fn recording_keeps_every_key_and_its_release() {
        let mut recorder = Recorder::default();
        assert!(recorder.key(CTRL, true).keep);
        assert!(recorder.key(SHIFT, true).keep);
        let heard = recorder.key(u32::from(b'K'), true);
        assert!(heard.keep);
        assert_eq!(
            heard.recorded,
            Some(Recorded::Hotkey(Hotkey::parse("Ctrl+Shift+K").unwrap()))
        );
        assert!(!recorder.finished(), "keys are still down");
        let repeat = recorder.key(u32::from(b'K'), true);
        assert!(repeat.keep, "a held key's repeats stay kept");
        assert_eq!(repeat.recorded, None);
        assert!(
            !recorder.key(u32::from(b'J'), true).keep,
            "a new key is the app's again"
        );
        assert!(!recorder.key(u32::from(b'J'), false).keep);
        assert!(recorder.key(u32::from(b'K'), false).keep);
        assert!(recorder.key(SHIFT, false).keep);
        assert!(!recorder.finished());
        assert!(recorder.key(CTRL, false).keep);
        assert!(recorder.finished());
    }

    #[test]
    fn recording_again_goes_on_with_the_modifiers_still_down() {
        let mut recorder = Recorder::default();
        recorder.key(CTRL, true);
        recorder.key(u32::from(b'K'), true);
        recorder.again();
        recorder.key(u32::from(b'K'), false);
        assert!(!recorder.finished());
        assert_eq!(
            recorder.key(u32::from(b'J'), true).recorded,
            Some(Recorded::Hotkey(Hotkey::parse("Ctrl+J").unwrap()))
        );
    }

    #[test]
    fn keys_typed_into_a_window_are_a_shortcut_by_name() {
        let ctrl = mods(true, false, false, false);
        assert_eq!(Hotkey::typed(ctrl, "k"), Ok(keys("Ctrl+K")));
        assert_eq!(Hotkey::typed(ctrl, "f5"), Ok(keys("Ctrl+F5")));
        assert_eq!(Hotkey::typed(ctrl, "space"), Ok(keys("Ctrl+Space")));
        assert_eq!(Hotkey::typed(ctrl, "tab"), Err(Refused::Key));
        assert_eq!(
            Hotkey::typed(Mods::default(), "k"),
            Err(Refused::NeedsModifier)
        );
    }

    #[test]
    fn a_refused_press_keeps_recording() {
        let mut recorder = Recorder::default();
        let heard = recorder.key(u32::from(b'F'), true);
        assert_eq!(heard.refused, Some(Refused::NeedsModifier));
        assert!(heard.keep && heard.recorded.is_none());
        recorder.key(u32::from(b'F'), false);
        recorder.key(ALT, true);
        assert_eq!(
            recorder.key(u32::from(b'G'), true).recorded,
            Some(Recorded::Hotkey(Hotkey::parse("Alt+G").unwrap()))
        );
    }

    #[test]
    fn escape_alone_cancels_but_not_with_a_modifier() {
        let mut recorder = Recorder::default();
        recorder.key(ALT, true);
        assert_eq!(recorder.key(ESCAPE, true).refused, Some(Refused::Key));
        recorder.key(ESCAPE, false);
        recorder.key(ALT, false);
        assert_eq!(
            recorder.key(ESCAPE, true).recorded,
            Some(Recorded::Cancelled)
        );
        recorder.key(ESCAPE, false);
        assert!(recorder.finished());
    }

    #[test]
    fn a_key_held_from_before_is_let_go_and_later_presses_pass() {
        let mut recorder = Recorder::default();
        assert!(!recorder.key(ALT, false).keep, "pressed before recording");
        recorder.key(CTRL, true);
        recorder.key(u32::from(b'1'), true);
        recorder.key(u32::from(b'1'), false);
        assert!(!recorder.finished());
        assert!(
            !recorder.key(u32::from(b'Q'), true).keep,
            "already recorded"
        );
        assert!(!recorder.key(u32::from(b'Q'), false).keep);
        recorder.key(CTRL, false);
        assert!(recorder.finished());
    }
}
