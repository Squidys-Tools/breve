//! Every kit breve has, as the Store lists it: its id, name and ledge, what it does and
//! reaches for, and what it can be set to.

use super::{
    Kit, ai_stats, arrange, audio, calendar, camera, checksum, cleaner, copy_text, cutout, emoji,
    focus, lyrics, magnify, notifications, spotless, stats, stay_awake, switcher, weather,
};
use crate::icons::Icon;
use model::kit_options::Opt;

/// Every kit breve has, in the order a new lineup offers them and the Store lists them.
/// Weather is off at first, since finding where you are asks the system for your location; Audio and
/// Stay Awake too, three tiles fill a row; and Lyrics, Notifications, AI stats, Cleaner, Spotless,
/// Magnify, Copy text, the Emoji picker, Camera, Remove background and Arrange windows wait to be
/// asked for.
pub(crate) const CATALOG: [Entry; 19] = [
    Entry::new::<calendar::State>("calendar", "Calendar", true)
        .about(
            Category::Focus,
            Icon::Calendar,
            "Today, its week, and the month to browse",
            None,
        )
        .options(calendar::OPTIONS),
    // Saved under its first id.
    Entry::new::<focus::State>("pomodoro", "Focus mode", true)
        .about(
            Category::Focus,
            Icon::Timer,
            "A focus and break timer that chimes at the end",
            None,
        )
        .options(focus::OPTIONS),
    Entry::new::<stats::State>("stats", "System stats", true).about(
        Category::System,
        Icon::Cpu,
        "CPU, memory, disk and network at a glance",
        None,
    ),
    Entry::new::<switcher::State>("switcher", "Window switcher", true).about(
        Category::System,
        Icon::Copy,
        if cfg!(windows) {
            "Alt+Tab as a grid of live thumbnails of every window"
        } else {
            "Alt+Tab as a grid of every window"
        },
        Some(if cfg!(windows) {
            "Takes Alt+Tab from Windows"
        } else {
            "Needs a key binding of your desktop's"
        }),
    ),
    Entry::new::<arrange::State>("arrange", "Arrange windows", false)
        .about(
            Category::System,
            Icon::Arrange,
            "Hold a key and flick toward where the window should go",
            Some(if cfg!(windows) {
                "Takes Caps Lock while it is held"
            } else {
                "Needs KDE or an X11 desktop"
            }),
        )
        .options(arrange::OPTIONS),
    Entry::new::<weather::State>("weather", "Weather", false)
        .about(
            Category::Glance,
            Icon::SunCloud,
            "Now, today's high and low, and the next hours",
            Some("Uses your location"),
        )
        .options(weather::OPTIONS),
    Entry::new::<audio::State>("audio", "Audio", false).about(
        Category::Media,
        Icon::VolumeHigh,
        "A volume slider and mute for every app playing",
        None,
    ),
    Entry::new::<stay_awake::State>("awake", "Stay Awake", false)
        .about(
            Category::System,
            Icon::Coffee,
            "Keeps the PC and screen awake as long as you choose",
            None,
        )
        .options(stay_awake::OPTIONS),
    Entry::new::<lyrics::State>("lyrics", "Lyrics", false).about(
        Category::Media,
        Icon::Music,
        "The line being sung, in time with the song",
        Some("Looks songs up on LRCLIB"),
    ),
    Entry::new::<notifications::State>("notifications", "Notifications", false).about(
        Category::Glance,
        Icon::Bell,
        "Your notifications in the notch, to open or clear",
        Some("Asks for notification access"),
    ),
    Entry::new::<ai_stats::State>("aistats", "AI stats", false).about(
        Category::Focus,
        Icon::Sparkles,
        "Your Claude Code and Codex cost and tokens",
        Some("Reads their transcripts, fetches prices"),
    ),
    Entry::new::<checksum::State>("checksum", "Checksum", false).about(
        Category::System,
        Icon::CheckCircle,
        "Copy a file's SHA-256 from its right-click menu",
        None,
    ),
    Entry::new::<cleaner::State>("cleaner", "Cleaner", false).about(
        Category::System,
        Icon::Delete,
        "Move caches and temporary files to the trash",
        Some("Looks through your cache folders"),
    ),
    Entry::new::<spotless::State>("spotless", "Spotless", false)
        .about(
            Category::System,
            Icon::Lock,
            "Locks the keyboard and dims the screens while you wipe them",
            None,
        )
        .options(spotless::OPTIONS),
    Entry::new::<magnify::State>("magnify", "Magnify", false).about(
        Category::System,
        Icon::Search,
        "A round glass that magnifies what is under the pointer",
        Some("Reads the screen when you ask"),
    ),
    Entry::new::<copy_text::State>("copytext", "Copy text", false)
        .about(
            Category::System,
            Icon::CopyText,
            "Drag over anything on the screen to copy its text",
            Some(if cfg!(windows) {
                "Reads the screen when you ask"
            } else {
                "Reads the screen when you ask, needs tesseract"
            }),
        )
        .options(copy_text::OPTIONS),
    Entry::new::<emoji::State>("emoji", "Emoji picker", false)
        .about(
            Category::System,
            Icon::Smile,
            "Search every emoji from a shortcut or the launcher",
            None,
        )
        .options(emoji::OPTIONS),
    Entry::new::<camera::State>("camera", "Camera", false).about(
        Category::Media,
        Icon::Camera,
        "A mirror in the notch, to check yourself before a call",
        Some("Uses your camera while it shows"),
    ),
    Entry::new::<cutout::State>("cutout", "Remove background", false).about(
        Category::Media,
        Icon::RemoveBackground,
        "Lifts the subject out of a picture, on this PC",
        Some("Fetches its model once"),
    ),
];

/// A kit as the catalog lists it, and as the Store shows it.
pub(crate) struct Entry {
    /// Its name in the saved lineup: a lowercase word, never changed once shipped.
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) category: Category,
    pub(crate) icon: Icon,
    /// What it does, in a line under its name in the Store.
    pub(crate) line: &'static str,
    /// What it reaches beyond breve for, if anything: said beside the line, before it is on.
    pub(crate) needs: Option<&'static str>,
    /// What it can be set to, on its pane in the Store.
    pub(crate) options: &'static [Opt],
    pub(super) on_at_first: bool,
    pub(super) make: fn() -> Box<dyn Kit>,
}

impl Entry {
    const fn new<D: Kit + Default>(id: &'static str, name: &'static str, on: bool) -> Self {
        Entry {
            id,
            name,
            category: Category::Glance,
            icon: Icon::Kits,
            line: "",
            needs: None,
            options: &[],
            on_at_first: on,
            make: make::<D>,
        }
    }

    const fn about(
        self,
        category: Category,
        icon: Icon,
        line: &'static str,
        needs: Option<&'static str>,
    ) -> Self {
        Entry {
            category,
            icon,
            line,
            needs,
            ..self
        }
    }

    const fn options(self, options: &'static [Opt]) -> Self {
        Entry { options, ..self }
    }
}

/// The Store's ledges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Category {
    Focus,
    Glance,
    Media,
    System,
}

impl Category {
    pub(crate) const ALL: [Category; 4] = [
        Category::Focus,
        Category::Glance,
        Category::Media,
        Category::System,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Category::Focus => "Focus",
            Category::Glance => "At a glance",
            Category::Media => "Media",
            Category::System => "System",
        }
    }
}

fn make<D: Kit + Default>() -> Box<dyn Kit> {
    Box::new(D::default())
}
