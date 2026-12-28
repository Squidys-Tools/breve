//! The interface's icons: Lunicons (https://lunicons.app, `assets/icons/LICENSE.md`), built into
//! the exe and drawn by GPUI as SVG masks in the colour each use gives. Outline style but the
//! media controls, which are solid, and `Gear`, for where `Settings` is too small to read.

use std::borrow::Cow;

use gpui::{AssetSource, Hsla, Result, SharedString, Svg, prelude::*, px, svg};

macro_rules! icons {
    ($($name:ident => $file:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Icon { $($name,)* }

        impl Icon {
            fn path(self) -> &'static str {
                match self { $(Icon::$name => concat!("icons/", $file, ".svg"),)* }
            }
        }

        fn bytes(path: &str) -> Option<&'static [u8]> {
            match path {
                $(concat!("icons/", $file, ".svg") =>
                    Some(include_bytes!(concat!("../assets/icons/", $file, ".svg"))),)*
                _ => None,
            }
        }
    };
}

icons! {
    Add => "add",
    Archive => "archive",
    ArrowDown => "arrow-down",
    ArrowUp => "arrow-up",
    Arrange => "arrange",
    Stash => "stash",
    Backspace => "backspace",
    Bell => "bell",
    Brightness => "brightness",
    Buds => "buds",
    Calendar => "calendar",
    Camera => "camera",
    CheckCircle => "check-circle",
    ChevronDown => "chevron-down",
    ChevronLeft => "chevron-left",
    ChevronRight => "chevron-right",
    Close => "close",
    Coffee => "coffee",
    Cloud => "cloud",
    Combine => "combine",
    Compress => "compress",
    Convert => "convert",
    Copy => "copy",
    CopyText => "copy-text",
    Cpu => "cpu",
    Delete => "delete",
    Display => "display",
    Download => "download",
    Drizzle => "drizzle",
    Enter => "enter",
    File => "file",
    Fire => "fire",
    Fog => "fog",
    Folder => "folder",
    FolderExport => "folder-export",
    Gear => "gear",
    Gif => "gif",
    Headphones => "headphones",
    Home => "home",
    Inbox => "inbox",
    Location => "location",
    Lock => "lock",
    Minus => "minus",
    Moon => "moon",
    Music => "music",
    MoonCloud => "moon-cloud",
    Next => "next",
    Open => "open",
    Pause => "pause",
    Phone => "phone",
    Play => "play",
    Previous => "previous",
    Rain => "rain",
    RemoveBackground => "remove-background",
    RemoveMetadata => "remove-metadata",
    Rename => "rename",
    Reset => "reset",
    Repeat => "repeat",
    RepeatOne => "repeat-one",
    Resize => "resize",
    Rotate => "rotate",
    Search => "search",
    Settings => "settings",
    Shrink => "shrink",
    Shuffle => "shuffle",
    Smile => "smile",
    Snow => "snow",
    Sparkles => "sparkles",
    Speaker => "speaker",
    Stop => "stop",
    StemBuds => "stem-buds",
    Sun => "sun",
    SunCloud => "sun-cloud",
    Thunder => "thunder",
    Tick => "tick",
    Timer => "timer",
    Tray => "tray",
    Trim => "trim",
    Unfold => "unfold",
    Unlock => "unlock",
    VolumeHigh => "volume-high",
    VolumeLow => "volume-low",
    VolumeMute => "volume-mute",
    VolumeOff => "volume-off",
    Kits => "kits",
    Zip => "zip",
}

/// The icons, for `Application::with_assets`.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(bytes(path).map(Cow::Borrowed))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

/// `icon` drawn `size` px square in `color`.
pub fn icon(icon: Icon, size: f32, color: impl Into<Hsla>) -> Svg {
    svg()
        .path(icon.path())
        .size(px(size))
        .flex_none()
        .text_color(color)
}
