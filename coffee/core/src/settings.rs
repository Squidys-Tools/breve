//! What can be switched on and off. One list, which the settings page is drawn from and the host
//! saves by: a new switch is a variant here and its arms.

use crate::Ask;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    Notch,
    Kits,
    Clipboard,
    Files,
    General,
}

impl Section {
    pub const ALL: [Section; 5] = [
        Section::Notch,
        Section::Kits,
        Section::Clipboard,
        Section::Files,
        Section::General,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Section::Notch => "Notch",
            Section::Kits => "Kits",
            Section::Clipboard => "Clipboard",
            Section::Files => "Files",
            Section::General => "General",
        }
    }
}

macro_rules! settings {
    ($($name:ident: $section:ident, $id:literal, $on:literal, $label:literal, $line:literal;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Setting { $($name,)* }

        impl Setting {
            pub const ALL: &[Setting] = &[$(Setting::$name,)*];

            pub fn section(self) -> Section {
                match self { $(Setting::$name => Section::$section,)* }
            }

            /// Its name in scripts and on disk, as today's breve has it.
            pub fn id(self) -> &'static str {
                match self { $(Setting::$name => $id,)* }
            }

            pub fn starts_on(self) -> bool {
                match self { $(Setting::$name => $on,)* }
            }

            pub fn label(self) -> &'static str {
                match self { $(Setting::$name => $label,)* }
            }

            pub fn line(self) -> &'static str {
                match self { $(Setting::$name => $line,)* }
            }
        }
    };
}

settings! {
    Black: Notch, "black", false, "Black notch", "Plain black instead of glass";
    Frosted: Notch, "frosted", false, "Frosted glass", "Easier to read than clear";
    OpenOnHover: Notch, "open-on-hover", false, "Open on hover", "Rest at the top to open it";
    VolumeHud: Notch, "volume-hud", true, "Volume", "The volume keys' level, in the notch";
    LockHud: Notch, "lock-hud", true, "Caps Lock", "Caps Lock and Num Lock, on or off";
    Glance: Notch, "glance", true, "Glance", "Downloads, Bluetooth audio and timers";
    Clipboard: Clipboard, "clipboard", true, "Clipboard history", "Keep what you copy, to paste it again later";
    Snippets: Clipboard, "snippets", true, "Expand snippets", "Type a keyword, get its text";
    SendTo: Files, "send-to", true, "Show in Send to", "In the right-click menu of files";
    Receive: Files, "receive", false, "Receive files", "From phones, with LocalSend";
    QuickConvert: Files, "quick-convert", true, "Quick convert", "A ring of conversions for picked files";
    Autostart: General, "autostart", false, "Start at login", "Start Breve when you sign in";
    Updates: General, "updates", true, "Check for updates", "Newer nightlies, installed on restart";
}

pub struct Settings {
    on: Vec<Setting>,
    pub section: Section,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            on: (Setting::ALL.iter().copied())
                .filter(|s| s.starts_on())
                .collect(),
            section: Section::Notch,
        }
    }
}

impl Settings {
    pub fn is_on(&self, setting: Setting) -> bool {
        self.on.contains(&setting)
    }

    /// What was saved, as breve starts.
    pub fn load(&mut self, setting: Setting, on: bool) {
        self.on.retain(|kept| *kept != setting);
        if on {
            self.on.push(setting);
        }
    }

    pub(crate) fn set(&mut self, setting: Setting, on: bool, asks: &mut Vec<Ask>) {
        self.load(setting, on);
        asks.push(Ask::SaveSetting(setting, on));
    }
}
