//! What was typed, taken apart: words, each to be found in the name or in the folders above it, and
//! the few filters (`ext:pdf`, `in:downloads`, `folder:`, `image:`, `!draft`).

use memchr::memmem::Finder;

use crate::fold::{Folded, extension_at, letters};
use crate::score::Typed;

/// What a word of the query is matched against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// The name, or a folder above it.
    NameOrPath,
    /// Only the folders above.
    Path,
}

pub struct Word {
    pub text: Vec<u8>,
    pub finder: Finder<'static>,
    pub place: Where,
    pub letters: u64,
    /// Has `*` or `?`: the whole name must fit it.
    pub glob: bool,
    /// To find it misspelt.
    pub typed: Option<Typed>,
}

/// Only files, or only folders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Only {
    Files,
    Folders,
}

#[derive(Default)]
pub struct Query {
    pub words: Vec<Word>,
    pub without: Vec<Word>,
    /// Any of these, folded, without the dot. Empty for any extension.
    pub extensions: Vec<Vec<u8>>,
    pub only: Option<Only>,
    /// The same with each `ray.pdf` as `ray` and `.pdf`, for the names with something in between.
    pub parted: Option<Box<Query>>,
}

const IMAGES: &str =
    "png jpg jpeg gif webp bmp tiff tif svg heic heif avif ico raw cr2 nef arw psd";
const VIDEOS: &str = "mp4 mkv mov avi webm wmv m4v mpg mpeg flv ts";
const AUDIO: &str = "mp3 wav flac m4a aac ogg opus wma aiff mid";
const DOCUMENTS: &str =
    "pdf doc docx odt rtf txt md tex epub xls xlsx ods csv ppt pptx odp key pages numbers";
const ARCHIVES: &str = "zip 7z rar tar gz xz bz2 zst tgz iso";

/// The extensions a kind of file has, for `image:` and the like.
fn kind(name: &str) -> Option<&'static str> {
    Some(match name {
        "image" | "images" | "pic" | "picture" | "photo" => IMAGES,
        "video" | "videos" => VIDEOS,
        "audio" | "music" => AUDIO,
        "doc" | "docs" | "document" => DOCUMENTS,
        "archive" | "zip" => ARCHIVES,
        _ => return None,
    })
}

impl Word {
    fn new(text: &str, place: Where) -> Option<Word> {
        let text = Folded::new(text.as_bytes()).text;
        if text.is_empty() {
            return None;
        }
        Some(Word {
            finder: Finder::new(&text).into_owned(),
            place,
            letters: text
                .split(|&byte| is_wild(byte))
                .fold(0, |all, piece| all | letters(piece)),
            glob: text.iter().any(|&byte| is_wild(byte)),
            typed: Typed::new(&text),
            text,
        })
    }
}

impl Word {
    /// The numbers in it that a name must have as they are, however loosely the rest is found: 2023
    /// is no misspelling of 2024. A short one can be a slip, or a version with its dots left out.
    pub fn numbers(&self) -> impl Iterator<Item = &[u8]> {
        const SHORTEST: usize = 3;
        (self.text.split(|byte| !byte.is_ascii_digit())).filter(|digits| digits.len() >= SHORTEST)
    }
}

/// Stands for something else in a glob.
pub fn is_wild(byte: u8) -> bool {
    byte == b'*' || byte == b'?'
}

/// Where the extension of a name typed as `ray.pdf` starts, with its dot. Not in `v1.2`.
fn extension_typed(word: &str) -> Option<usize> {
    let dot = word.rfind('.').filter(|&dot| dot > 0)?;
    let extension = &word.as_bytes()[dot + 1..];
    (extension.len() <= 5
        && extension.iter().all(u8::is_ascii_alphanumeric)
        && extension.iter().any(u8::is_ascii_alphabetic)
        && !word.bytes().any(is_wild))
    .then_some(dot)
}

/// Split at spaces, except inside quotes; whether each piece was quoted.
fn pieces(input: &str) -> Vec<(String, bool)> {
    let mut pieces = Vec::new();
    let mut piece = String::new();
    let mut quoted = false;
    let mut inside = false;
    for character in input.chars() {
        if character == '"' {
            inside = !inside;
            quoted = true;
        } else if character.is_whitespace() && !inside {
            if !piece.is_empty() {
                pieces.push((std::mem::take(&mut piece), quoted));
            }
            quoted = false;
        } else {
            piece.push(character);
        }
    }
    if !piece.is_empty() {
        pieces.push((piece, quoted));
    }
    pieces
}

impl Query {
    pub fn new(input: &str) -> Query {
        let mut query = Query::read(input, false);
        let parted = Query::read(input, true);
        if parted.words.len() > query.words.len() {
            query.parted = Some(Box::new(parted));
        }
        query
    }

    fn read(input: &str, parted: bool) -> Query {
        let mut query = Query::default();
        for (piece, quoted) in pieces(input) {
            if quoted && !piece.contains(':') {
                query.words.extend(Word::new(&piece, Where::NameOrPath));
            } else {
                query.piece(&piece, parted);
            }
        }
        query
    }

    fn piece(&mut self, piece: &str, parted: bool) {
        if let Some(without) = piece.strip_prefix('!') {
            self.without.extend(Word::new(without, Where::NameOrPath));
            return;
        }
        if let Some((filter, value)) = piece.split_once(':')
            && self.filter(&filter.to_lowercase(), value)
        {
            return;
        }
        // A path: its last part is looked for in the name, those before it in the folders above.
        let mut parts = piece.rsplit(['/', '\\']);
        if let Some(last) = parts.next() {
            let (name, extension) = last.split_at(match parted {
                true => extension_typed(last).unwrap_or(last.len()),
                false => last.len(),
            });
            self.words.extend(Word::new(name, Where::NameOrPath));
            self.words.extend(Word::new(extension, Where::NameOrPath));
        }
        for part in parts.filter(|part| *part != "~") {
            self.words.extend(Word::new(part, Where::Path));
        }
    }

    /// Whether `filter` is one, now part of the query.
    fn filter(&mut self, filter: &str, value: &str) -> bool {
        match filter {
            "ext" => {
                let extensions = value.split([',', ';', '|']);
                self.extensions.extend(
                    extensions
                        .map(|name| Folded::new(name.trim_start_matches('.').as_bytes()).text)
                        .filter(|name| !name.is_empty()),
                );
                return true;
            }
            "in" => {
                let parts = value.split(['/', '\\']).filter(|part| *part != "~");
                self.words
                    .extend(parts.filter_map(|part| Word::new(part, Where::Path)));
                return true;
            }
            "folder" | "folders" | "dir" => self.only = Some(Only::Folders),
            "file" | "files" => self.only = Some(Only::Files),
            _ => match kind(filter) {
                Some(extensions) => {
                    let extensions = extensions.split(' ');
                    self.extensions
                        .extend(extensions.map(|name| name.as_bytes().to_vec()));
                }
                None => return false,
            },
        }
        self.words.extend(Word::new(value, Where::NameOrPath));
        true
    }

    /// Nothing to look for.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.extensions.is_empty() && self.only.is_none()
    }

    /// Whether a file of this folded name can be in the results, its words aside.
    pub fn admits(&self, name: &[u8]) -> bool {
        (self.extensions.is_empty() || {
            let extension = &name[extension_at(name)..];
            self.extensions.iter().any(|wanted| wanted == extension)
        }) && !self.without.iter().any(|word| word.is_in(name))
    }
}

impl Word {
    /// Whether it is anywhere in `name`, folded.
    pub fn is_in(&self, name: &[u8]) -> bool {
        match self.glob {
            true => fits(&self.text, name),
            false => self.finder.find(name).is_some(),
        }
    }
}

/// Whether all of `name` fits `glob`, where `*` stands for anything and `?` for one byte of it.
pub fn fits(glob: &[u8], name: &[u8]) -> bool {
    let (mut at, mut from) = (0, 0);
    // Where to take up again after the last `*`, letting it stand for one byte more.
    let mut again = None;
    while from < name.len() {
        match glob.get(at) {
            Some(b'*') => {
                again = Some((at, from));
                at += 1;
            }
            Some(&byte) if byte == b'?' || byte == name[from] => {
                at += 1;
                from += 1;
            }
            _ => match again {
                Some((star, taken)) => {
                    again = Some((star, taken + 1));
                    at = star + 1;
                    from = taken + 1;
                }
                None => return false,
            },
        }
    }
    glob[at..].iter().all(|&byte| byte == b'*')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(query: &Query, place: Where) -> Vec<String> {
        (query.words.iter())
            .filter(|word| word.place == place)
            .map(|word| String::from_utf8_lossy(&word.text).into_owned())
            .collect()
    }

    #[test]
    fn words_split_at_spaces_and_not_inside_quotes() {
        let query = Query::new("  Annual \"Final Report\" ");
        assert_eq!(words(&query, Where::NameOrPath), ["annual", "final report"]);
        assert!(Query::new("   ").is_empty());
        assert!(Query::new("\"\"").is_empty());
    }

    #[test]
    fn a_path_looks_for_its_last_part_in_the_name() {
        for typed in ["~/Documents/tax/2024", r"Documents\tax\2024"] {
            let query = Query::new(typed);
            assert_eq!(words(&query, Where::NameOrPath), ["2024"]);
            assert_eq!(words(&query, Where::Path), ["tax", "documents"]);
        }
        let query = Query::new("downloads/");
        assert_eq!(words(&query, Where::Path), ["downloads"]);
        assert!(words(&query, Where::NameOrPath).is_empty());
    }

    #[test]
    fn filters_are_taken_out_of_the_words() {
        let query = Query::new("ext:PDF,.docx in:Downloads folder:tax !draft 12:30");
        assert_eq!(query.extensions, [b"pdf".to_vec(), b"docx".to_vec()]);
        assert_eq!(words(&query, Where::Path), ["downloads"]);
        assert_eq!(words(&query, Where::NameOrPath), ["tax", "12:30"]);
        assert_eq!(query.only, Some(Only::Folders));
        assert!(query.admits(b"tax.pdf"));
        assert!(!query.admits(b"tax.txt"));
        assert!(!query.admits(b"tax draft.pdf"));
        assert!(Query::new("image:cat").admits(b"cat.jpeg"));
    }

    #[test]
    fn a_name_typed_with_its_extension_is_also_taken_apart() {
        let parted = |typed| {
            Some(words(
                Query::new(typed).parted.as_deref()?,
                Where::NameOrPath,
            ))
        };
        assert_eq!(parted("ray.png"), Some(vec!["ray".into(), ".png".into()]));
        assert_eq!(
            parted("tax ray.7z"),
            Some(vec!["tax".into(), "ray".into(), ".7z".into()])
        );
        for whole in [
            "ray",
            ".png",
            "ray.",
            "v1.2",
            "*.png",
            "\"ray.png\"",
            "St. Anton",
        ] {
            assert_eq!(parted(whole), None, "{whole}");
        }
    }

    #[test]
    fn a_glob_fits_the_whole_name() {
        for (glob, name, fit) in [
            ("*.mp4", "clip.mp4", true),
            ("*.mp4", "clip.mp4.part", false),
            ("img_????.jpg", "img_0042.jpg", true),
            ("img_????.jpg", "img_42.jpg", false),
            ("a*b*c", "a-b-b-c", true),
            ("*", "", true),
        ] {
            assert_eq!(fits(glob.as_bytes(), name.as_bytes()), fit, "{glob} {name}");
        }
    }
}
