//! How well a word fits a name: a cost on the same scale as `rank`, lower for a better fit.

use memchr::memmem;

use memchr::memmem::Finder;

use crate::fold::extension_at;
use crate::query::{Word, fits};

/// The whole name, or all of it before the extension.
pub const EXACT: u32 = 0;
/// The name starts with the word, and the word ends there.
const NAME_START: u32 = 15;
const NAME_START_PART: u32 = 25;
/// A word inside the name starts with it.
pub const WORD_START: u32 = 35;
const WORD_START_PART: u32 = 45;
/// `.png` before the end of the name: in `photo.png.bak`, or not all typed yet.
const NOT_LAST: u32 = 85;
/// The word is in the path rather than in the name.
pub const IN_PATH: u32 = 60;
pub const INSIDE: u32 = 110;
/// The name's words start with the query's letters in turn: `vsc` for Visual Studio Code.
pub const INITIALS: u32 = 150;
/// Each wrong, missing, extra or swapped letter.
pub const TYPO: u32 = 80;
/// The query's letters in turn, with others between: `brvcfg` for breve-config. Each of those
/// adds `SKIPPED_LETTER`.
const SKIPPED: u32 = 180;
const SKIPPED_LETTER: u32 = 4;

/// The cost of `word` in the folded name `text`, where `starts` tells whether a word starts at a
/// place in it. None when it isn't there.
pub fn cost(word: &Word, text: &[u8], starts: impl Fn(usize) -> bool) -> Option<u32> {
    if word.glob {
        return fits(&word.text, text).then_some(WORD_START);
    }
    cost_of(&word.finder, text, starts)
}

fn cost_of(finder: &Finder, text: &[u8], starts: impl Fn(usize) -> bool) -> Option<u32> {
    let length = finder.needle().len();
    let mut inside = false;
    let mut from = 0;
    while let Some(found) = finder.find(&text[from..]) {
        let at = from + found;
        let end = at + length;
        let whole = || starts(end) || text.get(end).is_none_or(|byte| !is_letter(*byte));
        if at == 0 {
            return Some(if end == text.len() || end + 1 == extension_at(text) {
                EXACT
            } else if whole() {
                NAME_START
            } else {
                NAME_START_PART
            });
        }
        if text[at] == b'.' && end != text.len() {
            return Some(NOT_LAST);
        }
        // What was typed may itself start with punctuation: `.pdf`, `_final`.
        if starts(at) || !is_letter(text[at]) {
            return Some(if whole() { WORD_START } else { WORD_START_PART });
        }
        inside = true;
        from = at + 1;
    }
    inside.then_some(INSIDE)
}

fn is_letter(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte >= 0x80
}

/// How many typos a word may have: none in a short one, which would then match nearly anything.
pub fn typos(length: usize) -> u32 {
    match length {
        0..=4 => 0,
        5..=8 => 1,
        _ => 2,
    }
}

/// As [`cost`], for a word that isn't in the name as typed: as the initials of its words, with
/// typos, or with letters skipped, but with its numbers right. `starts` are the places where the name's words start.
pub fn loose_cost(word: &Word, text: &[u8], starts: &[u32]) -> Option<u32> {
    let letters = &word.text;
    if !(word.numbers()).all(|number| memmem::find(text, number).is_some()) {
        return None;
    }
    if letters.len() >= 2 && initials(letters, text, starts) {
        return Some(INITIALS);
    }
    // The first letter is hardly ever the wrong one, and most names have none that start with it.
    let started = || {
        (starts.iter())
            .map(|&start| &text[start as usize..])
            .filter(|rest| rest.first() == letters.first())
    };
    let typed = word.typed.as_ref();
    let typos = typed.and_then(|typed| started().filter_map(|rest| typed.distance(rest)).min());
    let skipped = || started().filter_map(|rest| skipped(letters, rest)).min();
    match typos {
        Some(typos) => Some(INSIDE + typos * TYPO),
        None => Some(SKIPPED + skipped()? * SKIPPED_LETTER),
    }
}

/// How many letters are between those of `word`, found in turn from the start of `text` on. None
/// if they aren't all there, or so far apart that they would be in nearly any long name.
fn skipped(word: &[u8], text: &[u8]) -> Option<u32> {
    const SHORTEST: usize = 3;
    if word.len() < SHORTEST {
        return None;
    }
    let mut rest = text.iter().take(3 * word.len()).enumerate();
    let mut last = 0;
    for wanted in word {
        last = rest.find(|(_, byte)| *byte == wanted)?.0;
    }
    Some((last + 1 - word.len()) as u32)
}

/// Whether `word` is made of the beginnings of the name's words, in turn, skipping none between.
fn initials(word: &[u8], text: &[u8], starts: &[u32]) -> bool {
    fn from(word: &[u8], text: &[u8], starts: &[u32]) -> bool {
        let Some((&start, later)) = starts.split_first() else {
            return word.is_empty();
        };
        if word.is_empty() {
            return true;
        }
        let end = later.first().map_or(text.len(), |&next| next as usize);
        let common = (text[start as usize..end].iter())
            .zip(word)
            .take_while(|(a, b)| a == b)
            .count();
        (1..=common)
            .rev()
            .any(|taken| from(&word[taken..], text, later))
    }
    (0..starts.len()).any(|first| from(word, text, &starts[first..]))
}

/// A word to compare with the beginnings of others, allowing typos: Myers' and Hyyrö's way, which
/// works out a whole column of the usual table of distances at once, a bit for each letter.
pub struct Typed {
    /// Where in the word each byte is, a bit for each place.
    places: Box<[u64; 256]>,
    length: u32,
    allowed: u32,
}

impl Typed {
    /// None for a word too short to have typos.
    pub fn new(word: &[u8]) -> Option<Typed> {
        let allowed = typos(word.len());
        if allowed == 0 {
            return None;
        }
        let word = &word[..word.len().min(64)];
        let mut places = Box::new([0; 256]);
        for (at, &byte) in word.iter().enumerate() {
            places[usize::from(byte)] |= 1 << at;
        }
        Some(Typed {
            places,
            length: word.len() as u32,
            allowed,
        })
    }

    /// The fewest wrong, missing, extra or swapped letters between the word and any beginning of
    /// `text`. None past those allowed.
    fn distance(&self, text: &[u8]) -> Option<u32> {
        let last = 1u64 << (self.length - 1);
        let (mut up, mut down) = (u64::MAX, 0u64);
        let (mut diagonal, mut previous) = (0u64, 0u64);
        let mut distance = self.length;
        let mut fewest = self.length;
        let longest = self.length + self.allowed;
        for (&byte, read) in text.iter().zip(1..=longest) {
            let here = self.places[usize::from(byte)];
            let swapped = ((!diagonal & here) << 1) & previous;
            diagonal = ((here & up).wrapping_add(up) ^ up) | here | down | swapped;
            let right = down | !(diagonal | up);
            let left = diagonal & up;
            distance += u32::from(right & last != 0);
            distance -= u32::from(left & last != 0);
            fewest = fewest.min(distance);
            // Each letter more takes off one at most.
            if distance > self.allowed + longest - read {
                break;
            }
            let right = right << 1 | 1;
            up = left << 1 | !(diagonal | right);
            down = right & diagonal;
            previous = here;
        }
        (fewest <= self.allowed).then_some(fewest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fold::Folded;
    use crate::query::Query;

    fn of(word: &str, name: &str) -> Option<u32> {
        let query = Query::new(word);
        let folded = Folded::new(name.as_bytes());
        cost(&query.words[0], &folded.text, |at| {
            folded.starts.contains(&(at as u32))
        })
    }

    fn loose(word: &str, name: &str) -> Option<u32> {
        let folded = Folded::new(name.as_bytes());
        loose_cost(&Query::new(word).words[0], &folded.text, &folded.starts)
    }

    #[test]
    fn the_better_the_fit_the_lower_the_cost() {
        let fits = [
            "Report.pdf",
            "report 2024.pdf",
            "reports.pdf",
            "annual report.pdf",
            "AnnualReporting.pdf",
            "misreported.pdf",
        ];
        let costs: Vec<u32> = (fits.iter())
            .map(|name| of("report", name).unwrap())
            .collect();
        assert!(costs.is_sorted_by(|a, b| a < b), "{costs:?}");
        assert_eq!(of("report", "repo.pdf"), None);
        assert_eq!(of("*.pdf", "a.pdf"), Some(WORD_START));
        assert_eq!(of(".pdf", "a.pdf"), Some(WORD_START));
    }

    #[test]
    fn a_later_word_start_beats_an_earlier_middle() {
        assert_eq!(of("art", "chart-art.png"), Some(WORD_START));
    }

    #[test]
    fn initials_small_typos_and_skipped_letters_match_loosely() {
        assert_eq!(loose("vsc", "Visual Studio Code"), Some(INITIALS));
        assert_eq!(loose("visstu", "Visual Studio Code"), Some(INITIALS));
        assert_eq!(loose("vsx", "Visual Studio Code"), None);
        for typed in ["recieve", "receve", "recceive", "rexeive"] {
            assert_eq!(loose(typed, "receive.txt"), Some(INSIDE + TYPO), "{typed}");
        }
        assert_eq!(
            loose("presentaiton", "my presentation.pptx"),
            Some(INSIDE + TYPO)
        );
        assert_eq!(loose("recxyve", "receive.txt"), None);
        assert_eq!(loose("reed", "read.txt"), None);
        assert_eq!(loose("reed", "record-made.txt"), None);
        assert!(loose("brvcfg", "breve-config") < loose("brvcfg", "breve-old-config"));
        assert!(loose("brvcfg", "breve-old-config").is_some());
        assert_eq!(loose("rvcfg", "breve-config"), None);
        assert_eq!(loose("teceive", "receive.txt"), None);
    }
}
