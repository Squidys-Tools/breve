//! The app's on/off settings, in one list that both the tray icon's menu and the open notch's settings
//! page are built from. A new toggle is a variant here and an arm in each match below and in
//! `page`.

mod about;
mod controls;
mod page;
mod pane;
mod shortcuts;
mod store;

pub(crate) use page::{Effect, Section, State, WIDTH};

use crate::win32::sendto;
use crate::{autostart, clipboard, glance, hud, look, quick_convert, screenshot, update};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Black,
    Autostart,
    /// "Send to > Breve" in Explorer's right-click menu.
    SendTo,
    /// Keep what is copied (`clipboard`).
    Clipboard,
    /// Park each Win+Shift+S capture on the ledge (`screenshot`).
    Screenshots,
    /// Take the volume keys and show breve's HUD for them (`hud`).
    VolumeHud,
    /// Show a HUD for Caps Lock and Num Lock (`hud`).
    LockHud,
    /// Downloads and Bluetooth audio in the notch (`glance`).
    Glance,
    /// The open notch's glass follows the screen (`look`).
    LiveGlass,
    /// A nightly checks for a newer one and downloads it (`update`).
    Updates,
    /// A shortcut opens a ring of conversions for Explorer's selection (`quick_convert`).
    QuickConvert,
}

impl Setting {
    /// In the order the menu and the page show them.
    pub const ALL: [Setting; 11] = [
        Setting::Black,
        Setting::LiveGlass,
        Setting::Autostart,
        Setting::SendTo,
        Setting::Clipboard,
        Setting::Screenshots,
        Setting::QuickConvert,
        Setting::VolumeHud,
        Setting::LockHud,
        Setting::Glance,
        Setting::Updates,
    ];

    /// The label, with `&` before the menu's mnemonic.
    pub fn menu_label(self) -> &'static str {
        match self {
            Setting::Black => "&Black notch",
            Setting::LiveGlass => "Live &glass",
            Setting::Autostart => "Start with &Windows",
            Setting::SendTo => "Show in Sen&d to",
            Setting::Clipboard => "Clipboard &history",
            Setting::Screenshots => "&Screenshots to the ledge",
            Setting::VolumeHud => "&Volume HUD",
            Setting::LockHud => "&Caps Lock HUD",
            Setting::Glance => "G&lance",
            Setting::Updates => "Check for &updates",
            Setting::QuickConvert => "&Quick convert",
        }
    }

    /// Its name in `breve --do set <id> on|off` (`command`). Scripts rely on it: never rename one.
    pub fn id(self) -> &'static str {
        match self {
            Setting::Black => "black",
            Setting::LiveGlass => "live-glass",
            Setting::Autostart => "autostart",
            Setting::SendTo => "send-to",
            Setting::Clipboard => "clipboard",
            Setting::Screenshots => "screenshots",
            Setting::VolumeHud => "volume-hud",
            Setting::LockHud => "lock-hud",
            Setting::Glance => "glance",
            Setting::Updates => "updates",
            Setting::QuickConvert => "quick-convert",
        }
    }

    pub fn label(self) -> String {
        self.menu_label().replace('&', "")
    }

    /// Read from where the setting is kept, so every surface agrees with it.
    pub fn is_on(self) -> bool {
        match self {
            Setting::Black => look::is_black(),
            Setting::LiveGlass => look::is_live_lens(),
            Setting::Autostart => autostart::is_enabled(),
            Setting::SendTo => sendto::is_enabled(),
            Setting::Clipboard => clipboard::is_enabled(),
            Setting::Screenshots => screenshot::is_enabled(),
            Setting::VolumeHud => hud::takes_volume_keys(),
            Setting::LockHud => hud::shows_lock_keys(),
            Setting::Glance => glance::is_enabled(),
            Setting::Updates => update::is_enabled(),
            Setting::QuickConvert => quick_convert::is_enabled(),
        }
    }

    pub fn set(self, on: bool) -> windows::core::Result<()> {
        match self {
            Setting::Black => look::set_black(on),
            Setting::LiveGlass => look::set_live_lens(on),
            Setting::Autostart if on => std::env::current_exe()
                .map_err(windows::core::Error::from)
                .and_then(|exe| autostart::enable(&exe)),
            Setting::Autostart => autostart::disable(),
            Setting::SendTo if on => std::env::current_exe()
                .map_err(windows::core::Error::from)
                .and_then(|exe| sendto::enable(&exe)),
            Setting::SendTo => sendto::disable(),
            Setting::Clipboard => clipboard::set_enabled(on),
            Setting::Screenshots => screenshot::set_enabled(on),
            Setting::VolumeHud => hud::set_volume_keys(on),
            Setting::LockHud => hud::set_lock_keys(on),
            Setting::Glance => glance::set_enabled(on),
            Setting::Updates => update::set_enabled(on),
            Setting::QuickConvert => quick_convert::set_enabled(on),
        }
    }

    /// Flip the setting and save it. The new value, or `None` if it could not be saved.
    pub fn toggle(self) -> Option<bool> {
        let on = !self.is_on();
        match self.set(on) {
            Ok(()) => Some(on),
            Err(err) => {
                eprintln!("breve: could not change {}: {err}", self.label());
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::menu::access_key;

    #[test]
    fn every_option_has_its_own_access_key() {
        let mut keys: Vec<char> = (Setting::ALL.into_iter())
            .filter_map(|setting| access_key(setting.menu_label()))
            .map(|key| key.to_ascii_lowercase())
            .collect();
        assert_eq!(
            keys.len(),
            Setting::ALL.len(),
            "every option has an access key"
        );
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(
            keys.len(),
            Setting::ALL.len(),
            "two options share an access key"
        );
    }
}
