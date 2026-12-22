//! When what is typed is a keyword. Keys are heard one at a time on Windows ([`Typed`]); on Linux
//! an app tells of the text before its caret as it changes ([`grown`]). Both ask [`Watched`].

/// When a keyword gives way to its snippet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum When {
    /// At its last letter.
    #[default]
    AtOnce,
    /// At the space or punctuation after it, which stays.
    AfterDelimiter,
}

/// A keyword just typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub keyword: String,
    /// The delimiter typed after it, which goes back after the snippet.
    pub delimiter: Option<char>,
}

impl Match {
    /// What was typed, to take out: the keyword and its delimiter.
    pub fn typed(&self) -> String {
        self.keyword.chars().chain(self.delimiter).collect()
    }
}

/// The keywords to look out for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Watched {
    /// Longest first, so `;sign` isn't taken for a `;sig` before it.
    keywords: Vec<String>,
    when: When,
}

/// A word's letter: a keyword right after one is part of that word, not a keyword.
fn in_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn delimits(c: char) -> bool {
    c == ' ' || ".,;:!?)]}/".contains(c)
}

impl Watched {
    pub fn new(mut keywords: Vec<String>, when: When) -> Watched {
        keywords.retain(|keyword| !keyword.is_empty());
        keywords.sort_by_key(|keyword| std::cmp::Reverse(keyword.len()));
        Watched { keywords, when }
    }

    pub fn is_empty(&self) -> bool {
        self.keywords.is_empty()
    }

    /// The keyword that `before`, the text up to the caret, now ends in.
    pub fn ending(&self, before: &str) -> Option<Match> {
        let (before, delimiter) = match self.when {
            When::AtOnce => (before, None),
            When::AfterDelimiter => {
                let last = before.chars().next_back().filter(|c| delimits(*c))?;
                (&before[..before.len() - last.len_utf8()], Some(last))
            }
        };
        let keyword = self.keywords.iter().find(|keyword| {
            (before.strip_suffix(keyword.as_str()))
                .is_some_and(|rest| !rest.chars().next_back().is_some_and(in_word))
        })?;
        Some(Match {
            keyword: keyword.clone(),
            delimiter,
        })
    }

    /// The most characters a match and the one before it take.
    fn reach(&self) -> usize {
        let longest = self.keywords.iter().map(|keyword| keyword.chars().count());
        longest.max().unwrap_or(0) + 2
    }
}

/// A key as the watcher hears it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Backspace,
    /// Anything that may have moved the caret or changed the text some other way: an arrow, a
    /// shortcut, a click, another window.
    Other,
}

/// The last few characters typed in a row, no more than the longest keyword needs.
#[derive(Debug, Default)]
pub struct Typed {
    recent: String,
}

impl Typed {
    pub fn key(&mut self, key: Key, watched: &Watched) -> Option<Match> {
        match key {
            Key::Char(c) => self.recent.push(c),
            Key::Backspace => {
                self.recent.pop();
                return None;
            }
            Key::Other => {
                self.recent.clear();
                return None;
            }
        }
        let found = watched.ending(&self.recent);
        if found.is_some() {
            self.recent.clear();
        }
        let extra = (self.recent.chars().count()).saturating_sub(watched.reach());
        if extra > 0 {
            self.recent = self.recent.chars().skip(extra).collect();
        }
        found
    }
}

/// Whether `now`, the text before the caret, is `before` with one more character typed. An app may
/// send only a window of its text, so only the ends are compared.
pub fn grown(before: &str, now: &str) -> bool {
    const ENDS: usize = 64;
    let Some(last) = now.chars().next_back() else {
        return false;
    };
    let rest = &now[..now.len() - last.len_utf8()];
    let (mut a, mut b) = (before.chars().rev(), rest.chars().rev());
    for _ in 0..ENDS {
        match (a.next(), b.next()) {
            (Some(x), Some(y)) if x == y => {}
            (None, None) => return true,
            _ => return false,
        }
    }
    true
}

/// How much of `before`, the text up to the caret, gives way to `text` when `typed` may have more
/// typed after it by now, in bytes; and the text, with that more where its caret goes, `back`
/// characters from its end.
pub fn caught_up(before: &str, typed: &str, text: &str, back: usize) -> Option<(usize, String)> {
    const LATE: usize = 32;
    let at = before.rfind(typed)?;
    let since = &before[at + typed.len()..];
    if since.chars().count() > LATE {
        return None;
    }
    let caret = (text.char_indices().rev().take(back).last()).map_or(text.len(), |(at, _)| at);
    let (left, right) = text.split_at(caret);
    Some((before.len() - at, format!("{left}{since}{right}")))
}
