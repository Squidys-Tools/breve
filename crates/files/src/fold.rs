//! How names are compared: in lower case, without accents, and with every place a word starts marked.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// A name as it is matched. `starts` holds the byte offsets in `text` where a word starts: after
/// punctuation, at a capital inside a word (`PowerShell`) and where digits meet letters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folded {
    pub text: Vec<u8>,
    pub starts: Vec<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Other,
    Lower,
    Upper,
    Digit,
}

fn class(character: char) -> Class {
    if character.is_numeric() {
        Class::Digit
    } else if character.is_uppercase() {
        Class::Upper
    } else if character.is_alphabetic() {
        Class::Lower
    } else {
        Class::Other
    }
}

fn starts_word(previous: Class, current: Class) -> bool {
    match current {
        Class::Other => false,
        Class::Digit => previous != Class::Digit,
        Class::Upper => previous != Class::Upper,
        Class::Lower => previous == Class::Other || previous == Class::Digit,
    }
}

impl Folded {
    pub fn new(name: &[u8]) -> Folded {
        let mut folded = Folded::default();
        folded.refill(name);
        folded
    }

    /// Fold `name` into this, keeping its memory.
    pub fn refill(&mut self, name: &[u8]) {
        self.text.clear();
        self.starts.clear();
        let mut previous = Class::Other;
        if name.is_ascii() {
            for &byte in name {
                let current = class(char::from(byte));
                if starts_word(previous, current) {
                    self.starts.push(self.text.len() as u32);
                }
                // The index marks word and name starts with control characters.
                let byte = if byte < b' ' { b' ' } else { byte };
                self.text.push(byte.to_ascii_lowercase());
                previous = current;
            }
            return;
        }
        for character in String::from_utf8_lossy(name).nfd() {
            if is_combining_mark(character) {
                continue;
            }
            let current = class(character);
            if starts_word(previous, current) {
                self.starts.push(self.text.len() as u32);
            }
            previous = current;
            for lower in character.to_lowercase().filter(|c| !is_combining_mark(*c)) {
                let lower = if lower < ' ' { ' ' } else { lower };
                let mut buffer = [0; 4];
                self.text
                    .extend_from_slice(lower.encode_utf8(&mut buffer).as_bytes());
            }
        }
    }
}

/// Which letters and digits a folded text has, one bit each, and one for everything else: a name
/// lacking a query's letters is ruled out without reading it.
pub fn letters(text: &[u8]) -> u64 {
    text.iter().fold(0, |mask, &byte| mask | letter(byte))
}

/// As [`letters`], with the letters its words start with in the bits above those.
pub fn summary(name: &Folded) -> u64 {
    let first = |&start: &u32| initial(name.text[start as usize]);
    (name.starts.iter().map(first)).fold(letters(&name.text), |mask, bit| mask | bit)
}

fn letter(byte: u8) -> u64 {
    match byte {
        b'a'..=b'z' => 1 << (byte - b'a'),
        b'0'..=b'9' => 1 << (26 + byte - b'0'),
        b' ' | b'-' | b'_' | b'.' => 0,
        _ => 1 << 36,
    }
}

/// The bit of [`summary`] for a word starting with `byte`.
pub fn initial(byte: u8) -> u64 {
    match byte {
        b'a'..=b'z' => 1 << (37 + byte - b'a'),
        _ => 1 << 63,
    }
}

/// Where a folded name's extension starts, after its last dot; its length when it has none.
pub fn extension_at(text: &[u8]) -> usize {
    match memchr::memrchr(b'.', text) {
        None | Some(0) => text.len(),
        Some(dot) => dot + 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(name: &str) -> Vec<String> {
        let folded = Folded::new(name.as_bytes());
        let mut ends: Vec<usize> = folded.starts.iter().map(|&at| at as usize).collect();
        ends.push(folded.text.len());
        ends.windows(2)
            .map(|pair| String::from_utf8_lossy(&folded.text[pair[0]..pair[1]]).into_owned())
            .collect()
    }

    #[test]
    fn names_fold_to_lower_case_without_accents() {
        for (name, folded) in [
            ("README.md", "readme.md"),
            ("Über.txt", "uber.txt"),
            ("U\u{308}ber.txt", "uber.txt"),
            ("ÉLÈVE", "eleve"),
            ("日本語.pdf", "日本語.pdf"),
            ("İstanbul", "istanbul"),
            ("a\u{1}b", "a b"),
        ] {
            assert_eq!(
                Folded::new(name.as_bytes()).text,
                folded.as_bytes(),
                "{name}"
            );
        }
    }

    #[test]
    fn words_start_after_punctuation_at_capitals_and_at_digits() {
        assert_eq!(
            words("annual-report_2024.pdf"),
            ["annual-", "report_", "2024.", "pdf"]
        );
        assert_eq!(words("PowerShell"), ["power", "shell"]);
        assert_eq!(words("HTMLParser"), ["htmlparser"]);
        assert_eq!(words("img0042b"), ["img", "0042", "b"]);
        assert_eq!(words("été_Été"), ["ete_", "ete"]);
    }

    #[test]
    fn a_name_that_is_not_unicode_still_folds() {
        let folded = Folded::new(b"caf\xe9 Menu");
        assert!(folded.text.ends_with(b" menu"));
        assert_eq!(folded.starts.len(), 2);
    }

    #[test]
    fn a_dot_file_has_no_extension() {
        assert_eq!(extension_at(b"photo.tar.gz"), 10);
        assert_eq!(extension_at(b".bashrc"), 7);
        assert_eq!(extension_at(b"makefile"), 8);
    }
}
