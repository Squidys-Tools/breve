//! The app's on/off settings, in one list that the open notch's settings page and `--do set` are
//! built from. A new toggle is a variant here and an arm in each match below.

mod about;
mod controls;
mod files;
mod history;
mod lock;
mod motion;
mod page;
mod pane;
mod shortcuts;
mod store;

pub(crate) use files::{pick_folder, read_files};
#[cfg(target_os = "linux")]
pub(crate) use lock::pick_file;
pub(crate) use page::{Effect, Section, State, WIDTH};

use crate::localsend::receive;
use crate::os::{sendto, typing};
use crate::{
    autostart, clipboard, exe, glance, hud, localsend, look, quick_convert, reveal, snippets,
    update,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Black,
    /// The cursor resting on the top edge opens the notch, not just the peek (`reveal`).
    OpenOnHover,
    Autostart,
    /// "Send to > Breve" in Explorer's right-click menu, "Send to Breve" in a Linux file manager's.
    SendTo,
    /// Keep what is copied (`clipboard`).
    Clipboard,
    /// Take the volume keys and show breve's HUD for them (`hud`).
    VolumeHud,
    /// Show a HUD for Caps Lock and Num Lock (`hud`).
    LockHud,
    /// Downloads and Bluetooth audio in the notch (`glance`).
    Glance,
    /// The open notch's glass follows the screen (`look`).
    LiveGlass,
    /// Frosted glass rather than clear, everywhere (`look`). The page offers it as a choice.
    Frosted,
    /// A nightly checks for a newer one and downloads it (`update`).
    Updates,
    /// A shortcut opens a ring of conversions for Explorer's selection (`quick_convert`).
    QuickConvert,
    /// A snippet's keyword gives way to it in any app (`snippets`).
    Snippets,
    /// Phones and computers nearby can send files here (`localsend::receive`).
    Receive,
    /// The system's lock request starts `breve --lock` (`lock`, Linux).
    LockScreen,
}

impl Setting {
    /// In the order the page shows them.
    pub const ALL: [Setting; 15] = [
        Setting::Black,
        Setting::Frosted,
        Setting::LiveGlass,
        Setting::OpenOnHover,
        Setting::Autostart,
        Setting::SendTo,
        Setting::Receive,
        Setting::Clipboard,
        Setting::QuickConvert,
        Setting::Snippets,
        Setting::VolumeHud,
        Setting::LockHud,
        Setting::Glance,
        Setting::Updates,
        Setting::LockScreen,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Setting::Black => "Black notch",
            Setting::LiveGlass => "Live glass",
            Setting::Frosted => "Glass",
            Setting::OpenOnHover => "Open on hover",
            Setting::Autostart if cfg!(windows) => "Start with Windows",
            Setting::Autostart => "Start at login",
            Setting::SendTo if cfg!(windows) => "Show in Send to",
            Setting::SendTo => "Send to Breve",
            Setting::Clipboard => "Clipboard history",
            Setting::VolumeHud => "Volume HUD",
            Setting::LockHud => "Caps Lock HUD",
            Setting::Glance => "Glance",
            Setting::Updates => "Check for updates",
            Setting::QuickConvert => "Quick convert",
            Setting::Snippets => "Expand snippets",
            Setting::Receive => "Receive files",
            Setting::LockScreen => "Lock screen",
        }
    }

    /// Whether the settings page offers it here: some wait for their Linux port.
    pub fn is_available(self) -> bool {
        match self {
            Setting::Black
            | Setting::Frosted
            | Setting::OpenOnHover
            | Setting::Autostart
            | Setting::SendTo
            | Setting::Clipboard
            | Setting::VolumeHud
            | Setting::Glance
            | Setting::Snippets
            | Setting::Updates
            | Setting::Receive
            | Setting::QuickConvert => true,
            Setting::LockScreen => cfg!(target_os = "linux"),
            Setting::LiveGlass | Setting::LockHud => cfg!(windows),
        }
    }

    /// Its name in `breve --do set <id> on|off` (`command`). Scripts rely on it: never rename one.
    pub fn id(self) -> &'static str {
        match self {
            Setting::Black => "black",
            Setting::LiveGlass => "live-glass",
            Setting::Frosted => "frosted",
            Setting::OpenOnHover => "open-on-hover",
            Setting::Autostart => "autostart",
            Setting::SendTo => "send-to",
            Setting::Clipboard => "clipboard",
            Setting::VolumeHud => "volume-hud",
            Setting::LockHud => "lock-hud",
            Setting::Glance => "glance",
            Setting::Updates => "updates",
            Setting::QuickConvert => "quick-convert",
            Setting::Snippets => "snippets",
            Setting::Receive => "receive",
            Setting::LockScreen => "lock-screen",
        }
    }

    /// Read from where the setting is kept, so every surface agrees with it.
    pub fn is_on(self) -> bool {
        match self {
            Setting::Black => look::is_black(),
            Setting::LiveGlass => look::is_live_lens(),
            Setting::Frosted => look::is_frosted(),
            Setting::OpenOnHover => reveal::opens_on_hover(),
            Setting::Autostart => autostart::is_enabled(),
            Setting::SendTo => sendto::is_enabled(),
            Setting::Clipboard => clipboard::is_enabled(),
            Setting::VolumeHud => hud::takes_volume_keys(),
            Setting::LockHud => hud::shows_lock_keys(),
            Setting::Glance => glance::is_enabled(),
            Setting::Updates => update::is_enabled(),
            Setting::QuickConvert => quick_convert::is_enabled(),
            Setting::Snippets => snippets::is_enabled(),
            Setting::Receive => localsend::receive::is_enabled(),
            #[cfg(target_os = "linux")]
            Setting::LockScreen => crate::lock::is_enabled(),
            #[cfg(not(target_os = "linux"))]
            Setting::LockScreen => false,
        }
    }

    pub fn set(self, on: bool) -> crate::os::Result<()> {
        match self {
            Setting::Black => look::set_black(on),
            Setting::LiveGlass => look::set_live_lens(on),
            Setting::Frosted => look::set_frosted(on),
            Setting::OpenOnHover => reveal::set_opens_on_hover(on),
            Setting::Autostart if on => autostart::enable(&exe::path()?),
            Setting::Autostart => autostart::disable(),
            Setting::SendTo if on => sendto::enable(&exe::path()?),
            Setting::SendTo => sendto::disable(),
            Setting::Clipboard => clipboard::set_enabled(on),
            Setting::VolumeHud => hud::set_volume_keys(on),
            Setting::LockHud => hud::set_lock_keys(on),
            Setting::Glance => glance::set_enabled(on),
            Setting::Updates => update::set_enabled(on),
            Setting::QuickConvert => quick_convert::set_enabled(on),
            Setting::Snippets => snippets::set_enabled(on),
            Setting::Receive => localsend::receive::set_enabled(on),
            #[cfg(target_os = "linux")]
            Setting::LockScreen => crate::lock::set_enabled(on),
            #[cfg(not(target_os = "linux"))]
            Setting::LockScreen => Ok(()),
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

impl Setting {
    /// The settings page's section that holds it.
    fn section(self) -> Section {
        match self {
            Setting::Black
            | Setting::Frosted
            | Setting::LiveGlass
            | Setting::OpenOnHover
            | Setting::VolumeHud
            | Setting::LockHud
            | Setting::Glance => Section::Notch,
            Setting::Clipboard => Section::Clipboard,
            Setting::Autostart
            | Setting::SendTo
            | Setting::QuickConvert
            | Setting::Snippets
            | Setting::Receive
            | Setting::Updates => Section::General,
            Setting::LockScreen => Section::Lock,
        }
    }

    /// The line under its label on the settings page.
    fn description(self) -> &'static str {
        match self {
            Setting::Black => "Plain black instead of glass",
            Setting::LiveGlass => "Glass follows the screen behind it",
            Setting::Frosted => "Frosted is easier to read",
            Setting::OpenOnHover => "Rest at the top to open it",
            Setting::Autostart => "Start Breve when you sign in",
            Setting::SendTo if cfg!(not(windows)) => "In the file manager's right-click menu",
            Setting::SendTo => "In Explorer's right-click menu",
            Setting::Clipboard => "Keep what you copy, to paste it again later",
            Setting::VolumeHud => "The volume keys' level, in the notch",
            Setting::LockHud => "Caps Lock and Num Lock, on or off",
            Setting::Glance => "Downloads, Bluetooth audio and timers",
            Setting::Updates => "Newer nightlies, installed on restart",
            Setting::QuickConvert => "A ring of conversions for Explorer's files",
            Setting::Snippets if !typing::works() => "Not on this desktop, only in the launcher",
            Setting::Snippets => "Type a keyword, get its text",
            Setting::Receive if receive::is_blocked() => "Not now: LocalSend itself is open",
            Setting::Receive => "From phones, with LocalSend",
            Setting::LockScreen => {
                "Lock with Breve when the system asks to, as loginctl lock-session does"
            }
        }
    }
}
