//! What the stand-in system has for the launcher: apps with made-up icons, commands and files.

use std::path::Path;

use breve_core::clipboard::Of;
use breve_core::{Picture, launcher};
use jiff::Zoned;
use model::clipboard::{Content, Entry as Copied};
use model::launcher::{Entry, Kind};

use crate::host::{disc, mix, paint, sunset};

/// An app, and the two colours its icon goes between.
const APPS: [(&str, u32, u32); 16] = [
    ("Atlas", 0x34c0a8, 0x1f7f9c),
    ("Blueprint", 0x4a8cff, 0x2a4fd0),
    ("Calculator", 0x8e8e93, 0x48484a),
    ("Drafts", 0xffd35c, 0xf29a2e),
    ("Ember", 0xff8a5c, 0xd63a3a),
    ("Files", 0x6ec1ff, 0x2f7de0),
    ("Flint", 0xff6f91, 0xb8327a),
    ("Granary", 0xe0b070, 0x9c6a34),
    ("Harbor", 0x5ad1e0, 0x2878b8),
    ("Journal", 0xf4f0e6, 0xcfc4a8),
    ("Kestrel", 0xb08cff, 0x6a3fd0),
    ("Mail", 0x62b0ff, 0x2260d8),
    ("Meadow", 0x9fe070, 0x3f9c4a),
    ("Notes", 0xffe27a, 0xe8b830),
    ("Studio", 0x5a5a66, 0x22222c),
    ("Terminal", 0x3a3a44, 0x101016),
];

const COMMANDS: [(&str, &str); 7] = [
    ("clipboard", "Clipboard History"),
    ("open ledge", "Show Ledge"),
    ("clear-ledge", "Clear Ledge"),
    ("open settings", "Breve Settings"),
    ("sound", "Switch Sound Output"),
    ("lock", "Lock Screen"),
    ("quit", "Quit Breve"),
];

const FILES: [&str; 9] = [
    "Documents/Trip budget.xlsx",
    "Documents/Budget 2026.pdf",
    "Documents/Meeting notes.txt",
    "Pictures/Beach sunset.jpg",
    "Pictures/Mountain hut.png",
    "Downloads/fedora-44.iso",
    "Projects/breve/notes.md",
    "Projects/breve/budget.rs",
    "Music/Halcyon Days.flac",
];

pub fn entries() -> Vec<Entry> {
    let apps = APPS.iter().map(|(name, _, _)| Entry {
        id: name.to_lowercase(),
        name: (*name).to_owned(),
        kind: Kind::App,
        path: Some(Path::new("/usr/share/applications").join(name.to_lowercase())),
        quick: match *name {
            "Files" => vec!["New Window".to_owned()],
            _ => Vec::new(),
        },
    });
    let commands = COMMANDS.iter().map(|(words, name)| Entry {
        id: format!("breve:{words}"),
        name: (*name).to_owned(),
        kind: Kind::Command,
        path: None,
        quick: Vec::new(),
    });
    apps.chain(commands).collect()
}

/// The files with every word of the search in their path.
pub fn files(search: &str) -> Vec<Entry> {
    let search = search.to_lowercase();
    let fits = |name: &&&str| {
        let name = name.to_lowercase();
        search.split_whitespace().all(|word| name.contains(word))
    };
    (FILES.iter().filter(fits))
        .map(|name| launcher::file(&Path::new("/home/me").join(name)))
        .collect()
}

/// What was copied before, over the last few days.
pub fn copies() -> Vec<Copied> {
    let now = time().map_or(0, |time| {
        u64::try_from(time.timestamp().as_second()).unwrap_or(0)
    });
    let text = |value: &str| Content::Text(value.to_owned());
    let code = "fn greet(name: &str) -> String {\n    // Said once, at the door.\n    let times = 3;\n    format!(\"Hello, {name}!\").repeat(times)\n}";
    let image = Content::Image {
        width: 1600,
        height: 1060,
        hash: 7,
    };
    let files = Content::Files(vec![
        "/home/me/Documents/Trip budget.xlsx".into(),
        "/home/me/Pictures/Beach sunset.jpg".into(),
    ]);
    let all = [
        (
            text(
                "The train leaves at 9:40 from platform 6, so meet by the clock at a quarter past. Bring the blue folder, and the spare key for the hut.",
            ),
            "Mail",
            40,
        ),
        (text("https://instant.coffee"), "Atlas", 60 * 12),
        (text(code), "Studio", 60 * 47),
        (text("#FF6B4A"), "Blueprint", 3600 * 2),
        (image, "Atlas", 3600 * 5),
        (files, "Files", 3600 * 26),
        (text("Halcyon Days, Nora Vale"), "Notes", 3600 * 30),
        (
            text("Two tickets for the late show, row F"),
            "Mail",
            3600 * 24 * 3,
        ),
    ];
    let entries = (1..).zip(all).map(|(id, (content, app, ago))| Copied {
        id,
        content,
        app: Some(Path::new("/usr/share/applications").join(app.to_lowercase())),
        copied: now - ago,
        pinned: id == 7,
        image_text: None,
    });
    entries.collect()
}

/// The picture of a copied image, of a file, or of the app that copied something.
pub fn picture(of: &Of) -> Option<Picture> {
    match of {
        Of::Image(_) => Some(sunset(480, 318, 3.0)),
        Of::Path(path) if path.starts_with("/home") => {
            let is_picture = path
                .extension()
                .is_some_and(|ext| ext == "jpg" || ext == "png");
            is_picture.then(|| sunset(108, 72, 5.0))
        }
        Of::Path(path) => icon(path.file_name()?.to_str()?),
    }
}

/// The stand-in's one moment.
pub fn time() -> Option<Zoned> {
    "2026-12-31T19:45:00-05:00[America/New_York]".parse().ok()
}

pub fn icon(id: &str) -> Option<Picture> {
    let at = APPS
        .iter()
        .position(|(name, _, _)| name.to_lowercase() == id)?;
    let channels = |color: u32| [16, 8, 0].map(|shift| ((color >> shift) & 0xff) as f32 / 255.0);
    let (light, dark) = (channels(APPS[at].1), channels(APPS[at].2));
    Some(paint(64, 64, |x, y| {
        let ground = mix(light, dark, y);
        // Each has a mark of its own: a ring, a dot or a bar, by where it is in the list.
        let mark = match at % 3 {
            0 => disc((x, y), (0.5, 0.5), 0.27, 0.03) - disc((x, y), (0.5, 0.5), 0.15, 0.03),
            1 => disc((x, y), (0.5, 0.5), 0.2, 0.03),
            _ => {
                (0.08 - (y - 0.5 - (x - 0.5) * 0.6).abs())
                    .mul_add(30.0, 0.5)
                    .clamp(0.0, 1.0)
                    * (0.28 - (x - 0.5).abs()).mul_add(30.0, 0.5).clamp(0.0, 1.0)
            }
        };
        mix(ground, [1.0, 1.0, 1.0], mark * 0.92)
    }))
}
