//! File search's rules: which folders it reads, as chosen in the settings, and what the launcher
//! says about a file it found. Finding them is the `breve-files` crate's.

use std::path::{Path, PathBuf};

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

/// The shortest search that lists files among the apps: a letter alone is in nearly every name.
pub const SHORTEST: usize = 2;
/// The files listed under the apps; the page for them has the rest.
pub const FEW: usize = 6;

/// An entry's id, and the saved name for how often it was opened, is this before its path.
pub const ID: &str = "file:";

pub fn id_of(path: &Path) -> String {
    format!("{ID}{}", path.display())
}

/// The folders and drives file search reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Places {
    /// The user's own folder, which is where most look.
    pub home: bool,
    /// Drives and folders switched on beside it, in the order they were.
    pub added: Vec<PathBuf>,
    /// The computer's own drives that were switched on by themselves, once.
    pub met: Vec<PathBuf>,
    /// Folders inside them that are not read.
    pub left_out: Vec<PathBuf>,
    /// Hidden files and folders too.
    pub hidden: bool,
}

impl Default for Places {
    fn default() -> Places {
        Places {
            home: true,
            added: Vec::new(),
            met: Vec::new(),
            left_out: Vec::new(),
            hidden: false,
        }
    }
}

impl Places {
    /// The places as [`Self::to_json`] saved them; a file that is no such thing is as if none was.
    pub fn from_json(text: &str) -> Places {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// The folders to read, given the user's own.
    pub fn roots(&self, home: Option<&Path>) -> Vec<PathBuf> {
        let home = home.filter(|_| self.home).map(Path::to_path_buf);
        home.into_iter().chain(self.added.iter().cloned()).collect()
    }

    /// Switch on each of the computer's own `drives` the first time it is seen, so one switched off
    /// stays off. Whether any was new.
    pub fn meet(&mut self, drives: &[PathBuf]) -> bool {
        let before = self.met.len();
        for drive in drives {
            if !self.met.contains(drive) {
                self.met.push(drive.clone());
                self.set(drive, true);
            }
        }
        self.met.len() > before
    }

    pub fn has(&self, place: &Path) -> bool {
        self.added.iter().any(|added| added == place)
    }

    /// Read `place` too, or no longer.
    pub fn set(&mut self, place: &Path, on: bool) {
        self.added.retain(|added| added != place);
        if on {
            self.left_out.retain(|left| left != place);
            self.added.push(place.to_path_buf());
        }
    }

    /// Read neither `folder` nor what is in it: one switched on itself is switched off.
    pub fn leave_out(&mut self, folder: &Path, home: Option<&Path>) {
        if home == Some(folder) {
            self.home = false;
            return;
        }
        if self.has(folder) {
            return self.set(folder, false);
        }
        if !self.left_out.iter().any(|left| left == folder) {
            self.left_out.push(folder.to_path_buf());
        }
    }

    pub fn take_back(&mut self, folder: &Path) {
        self.left_out.retain(|left| left != folder);
    }
}

/// What a file is, by its name: `PNG image`, `Folder`.
pub fn kind(path: &Path, is_folder: bool) -> String {
    use crate::transform::Kind;
    if is_folder {
        return "Folder".to_owned();
    }
    let extension = extension(path);
    let noun = match Kind::of(path) {
        Kind::Image => "image",
        Kind::Video => "video",
        Kind::Audio => "audio",
        Kind::Pdf => return "PDF".to_owned(),
        Kind::Other => "file",
    };
    match extension.len() {
        // Longer than any real one, it is a part of the name.
        1..=8 => format!("{} {noun}", extension.to_uppercase()),
        _ => "File".to_owned(),
    }
}

fn extension(path: &Path) -> String {
    let extension = path.extension().map(|end| end.to_string_lossy());
    extension.unwrap_or_default().to_lowercase()
}

/// Whether a file's text is drawn as code: in columns, with its words coloured.
pub fn is_code(path: &Path) -> bool {
    !matches!(
        extension(path).as_str(),
        "" | "txt" | "md" | "markdown" | "rst" | "log" | "srt" | "vtt" | "rtf" | "eml" | "ics"
    )
}

/// When a file was changed, in seconds since 1970: `3 Dec 2024, 14:05`.
pub fn date(seconds: u64, zone: TimeZone, hour_24: bool) -> String {
    let moment = i64::try_from(seconds).ok();
    let Some(Ok(moment)) = moment.map(Timestamp::from_second) else {
        return String::new();
    };
    let format = match hour_24 {
        true => "%-d %b %Y, %H:%M",
        false => "%-d %b %Y, %-I:%M %p",
    };
    moment.to_zoned(zone).strftime(format).to_string()
}

/// A folder as the launcher writes it: `~/Documents` for one in the user's own.
pub fn short(folder: &Path, home: Option<&Path>) -> String {
    let inside = home.and_then(|home| folder.strip_prefix(home).ok());
    match inside {
        Some(inside) if inside.as_os_str().is_empty() => "~".to_owned(),
        Some(inside) => Path::new("~").join(inside).display().to_string(),
        None => folder.display().to_string(),
    }
}

/// The start of a file as text, or None if it isn't any: at most `lines` lines, each no longer
/// than a preview could show.
pub fn text(bytes: &[u8], whole: bool, lines: usize) -> Option<String> {
    const WIDE: usize = 240;
    let text = match bytes {
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ if bytes.contains(&0) => return None,
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            // Cut off in the middle of a letter.
            Err(err) if !whole && err.error_len().is_none() => {
                String::from_utf8_lossy(&bytes[..err.valid_up_to()]).into_owned()
            }
            // An older code page: its plain letters are still worth showing.
            Err(_) if is_mostly_ascii(bytes) => String::from_utf8_lossy(bytes).into_owned(),
            Err(_) => return None,
        },
    };
    let text = text.trim_start_matches('\u{feff}');
    let shown: Vec<String> = (text.lines().take(lines))
        // GPUI draws a tab as a box.
        .map(|line| line.trim_end().chars().take(WIDE).collect::<String>())
        .map(|line| line.replace('\t', "    "))
        .collect();
    Some(shown.join("\n"))
}

fn is_mostly_ascii(bytes: &[u8]) -> bool {
    let plain = |byte: &&u8| byte.is_ascii_graphic() || byte.is_ascii_whitespace();
    bytes.iter().filter(plain).count() * 10 >= bytes.len() * 9
}

fn utf16(bytes: &[u8], read: fn([u8; 2]) -> u16) -> String {
    let units = bytes.as_chunks::<2>().0.iter().map(|pair| read(*pair));
    char::decode_utf16(units)
        .map(|letter| letter.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_added_left_out_and_saved() {
        let home = Path::new("/home/me");
        let mut places = Places::default();
        assert_eq!(places.roots(Some(home)), [home]);
        places.set(Path::new("/mnt/data"), true);
        places.set(Path::new("/mnt/data"), true);
        assert_eq!(places.roots(Some(home)), [home, Path::new("/mnt/data")]);
        places.leave_out(Path::new("/mnt/data/games"), Some(home));
        places.leave_out(Path::new("/mnt/data/games"), Some(home));
        assert_eq!(places.left_out, [Path::new("/mnt/data/games")]);
        assert_eq!(Places::from_json(&places.to_json()), places);
        // One left out and then added is read; one added and then left out isn't.
        places.set(Path::new("/mnt/data/games"), true);
        assert!(places.left_out.is_empty() && places.has(Path::new("/mnt/data/games")));
        places.leave_out(Path::new("/mnt/data/games"), Some(home));
        assert!(places.left_out.is_empty() && !places.has(Path::new("/mnt/data/games")));
        places.leave_out(home, Some(home));
        assert_eq!(places.roots(Some(home)), [Path::new("/mnt/data")]);
        assert_eq!(Places::from_json("not json"), Places::default());
        assert!(
            Places::from_json("{}").home,
            "what a newer breve adds has a default"
        );
    }

    #[test]
    fn a_drive_of_the_computer_is_switched_on_once() {
        let (first, second) = (PathBuf::from("/"), PathBuf::from("/mnt/data"));
        let mut places = Places::default();
        assert!(places.meet(std::slice::from_ref(&first)));
        assert!(places.has(&first));
        places.set(&first, false);
        assert!(places.meet(&[first.clone(), second.clone()]));
        assert!(!places.has(&first) && places.has(&second));
        assert!(!places.meet(&[first, second]));
    }

    #[test]
    fn a_file_is_described_by_its_name() {
        let kind = |name| kind(Path::new(name), false);
        assert_eq!(kind("a.PNG"), "PNG image");
        assert_eq!(kind("a.rs"), "RS file");
        assert_eq!(kind("a.pdf"), "PDF");
        assert_eq!(kind("Makefile"), "File");
        assert_eq!(kind("notes.of a long day"), "File");
        assert!(is_code(Path::new("a.rs")) && !is_code(Path::new("notes.md")));
    }

    #[test]
    fn dates_and_folders_read_as_a_person_writes_them() {
        assert_eq!(
            date(1_733_234_700, TimeZone::UTC, true),
            "3 Dec 2024, 14:05"
        );
        assert_eq!(
            date(1_733_234_700, TimeZone::UTC, false),
            "3 Dec 2024, 2:05 PM"
        );
        let home = Some(Path::new("/home/me"));
        assert_eq!(short(Path::new("/home/me"), home), "~");
        assert_eq!(short(Path::new("/mnt/data"), home), "/mnt/data");
        let inside = Path::new("~").join("Work").display().to_string();
        assert_eq!(short(Path::new("/home/me/Work"), home), inside);
    }

    #[test]
    fn text_is_told_from_other_files() {
        let whole = |bytes: &[u8]| text(bytes, true, 3);
        assert_eq!(whole(b"a\r\n\tb\nc\nd").as_deref(), Some("a\n    b\nc"));
        assert_eq!(whole(b"\x89PNG\0\0"), None);
        assert_eq!(whole("\u{feff}é".as_bytes()).as_deref(), Some("é"));
        assert_eq!(whole(b"\xff\xfeh\0i\0").as_deref(), Some("hi"));
        assert!(whole(b"Caf\xe9 au lait, s'il vous pla\xeet").is_some());
        assert_eq!(whole(&[0x80, 0x90, 0xa0, 0xb0]), None);
        // Cut in the middle of a letter, what is before it is shown.
        assert_eq!(text(&"aé".as_bytes()[..2], false, 3).as_deref(), Some("a"));
    }
}
