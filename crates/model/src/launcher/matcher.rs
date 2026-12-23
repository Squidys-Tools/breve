//! How a query matches an entry's name: exact, prefix, word, initials, substring and subsequence.

use super::bindings::Match;

const TIER_SIZE: u32 = 100_000_000;

/// The entry's whole alias, which the user gave it to be found by.
const ALIAS: u32 = 7;
const EXACT: u32 = 6;
const PREFIX: u32 = 5;
const WORD_PREFIX: u32 = 4;
const INITIALS: u32 = 3;
const SUBSTRING: u32 = 2;
const SUBSEQUENCE: u32 = 1;

const POSITION_MAX: u32 = 4_000_000;
const LENGTH_MAX: u32 = 2_000_000;
const COMPACT_MAX: u32 = 4_000_000;
const WORD_START_MAX: u32 = 2_000_000;
const SUBSEQUENCE_POSITION_MAX: u32 = 2_000_000;
const SUBSEQUENCE_LENGTH_MAX: u32 = 1_000_000;
const POSITION_CAP: usize = 256;
const LENGTH_CAP: usize = 256;
const INTRA_TIER_MAX: u32 =
    COMPACT_MAX + WORD_START_MAX + SUBSEQUENCE_POSITION_MAX + SUBSEQUENCE_LENGTH_MAX;

const _: () = assert!(INTRA_TIER_MAX < TIER_SIZE);

/// The matches that use may reorder among themselves: a higher band is listed first, whatever was
/// opened before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Band {
    /// The letters are only in order, somewhere in the name.
    Scattered,
    /// Inside a word.
    Inside,
    /// From the start of the name or of a word in it, or the words' initials.
    WordStart,
    Exact,
    Alias,
}

pub(crate) fn band(score: u32) -> Band {
    match score / TIER_SIZE {
        ALIAS => Band::Alias,
        EXACT => Band::Exact,
        INITIALS..=PREFIX => Band::WordStart,
        SUBSTRING => Band::Inside,
        _ => Band::Scattered,
    }
}

pub(crate) struct Text {
    chars: Vec<char>,
    initials: Vec<(usize, char)>,
}

impl Text {
    pub(crate) fn new(input: &str) -> Text {
        let mut chars = Vec::with_capacity(input.len());
        let mut initials = Vec::new();
        let mut start_next = true;
        let mut previous = None;
        for original in input.chars() {
            let separator =
                original.is_whitespace() || original == '-' || original == '_' || original == '.';
            let camel = previous
                .is_some_and(|before: char| before.is_lowercase() && original.is_uppercase());
            let starts_word = !separator && (start_next || camel);
            let mut first = true;
            for lowercase in original.to_lowercase() {
                let position = chars.len();
                chars.push(lowercase);
                if starts_word && first {
                    initials.push((position, lowercase));
                }
                first = false;
            }
            start_next = separator;
            previous = Some(original);
        }
        Text { chars, initials }
    }

    pub(crate) fn chars(&self) -> &[char] {
        &self.chars
    }

    fn word_start(&self, position: usize) -> bool {
        self.initials.iter().any(|&(start, _)| start == position)
    }
}

pub(crate) struct Query {
    whole: Text,
    words: Vec<Text>,
}

impl Query {
    pub(crate) fn new(input: &str) -> Query {
        let trimmed = input.trim();
        Query {
            whole: Text::new(trimmed),
            words: trimmed.split_whitespace().map(Text::new).collect(),
        }
    }
}

/// How well `query` matches `name`; higher is better, and None means it does not match.
#[cfg(any(test, feature = "test-support"))]
pub fn score(query: &str, name: &str) -> Option<u32> {
    let query = Query::new(query);
    let name = Text::new(name);
    score_text(&query, &name)
}

/// How well a search that finds an entry by its alias, `length` characters long, matches it: the
/// whole alias before any name, the start of one as the start of a name.
pub(crate) fn score_alias(found: Match, length: usize) -> u32 {
    match found {
        Match::Whole => placed(ALIAS, 0, length),
        Match::Start => placed(PREFIX, 0, length),
    }
}

pub(crate) fn score_text(query: &Query, name: &Text) -> Option<u32> {
    if query.words.is_empty() {
        return Some(0);
    }
    let whole = score_word(query.whole.chars(), name);
    if query.words.len() == 1 {
        return whole;
    }
    let mut worst = u32::MAX;
    for word in &query.words {
        worst = worst.min(score_word(word.chars(), name)?);
    }
    match whole {
        Some(whole_score) => Some(whole_score.max(worst)),
        None => Some(worst),
    }
}

fn score_word(query: &[char], name: &Text) -> Option<u32> {
    if query == name.chars() {
        return Some(placed(EXACT, 0, name.chars().len()));
    }
    if name.chars().starts_with(query) {
        return Some(placed(PREFIX, 0, name.chars().len()));
    }
    if let Some(position) = word_prefix(query, name) {
        return Some(placed(WORD_PREFIX, position, name.chars().len()));
    }
    if let Some(position) = initials(query, name) {
        return Some(placed(INITIALS, position, name.chars().len()));
    }
    if let Some(position) = substring(query, name.chars()) {
        return Some(placed(SUBSTRING, position, name.chars().len()));
    }
    subsequence(query, name).map(|alignment| {
        SUBSEQUENCE * TIER_SIZE
            + scaled(COMPACT_MAX, query.len(), alignment.span)
            + scaled(WORD_START_MAX, alignment.word_starts, query.len())
            + inverted(SUBSEQUENCE_POSITION_MAX, alignment.start, POSITION_CAP)
            + inverted(SUBSEQUENCE_LENGTH_MAX, name.chars().len(), LENGTH_CAP)
    })
}

fn placed(tier: u32, position: usize, length: usize) -> u32 {
    tier * TIER_SIZE
        + inverted(POSITION_MAX, position, POSITION_CAP)
        + inverted(LENGTH_MAX, length, LENGTH_CAP)
}

fn scaled(maximum: u32, numerator: usize, denominator: usize) -> u32 {
    if denominator == 0 {
        return 0;
    }
    (u64::from(maximum) * numerator as u64 / denominator as u64) as u32
}

fn inverted(maximum: u32, value: usize, cap: usize) -> u32 {
    scaled(maximum, cap.saturating_sub(value.min(cap)), cap)
}

fn word_prefix(query: &[char], name: &Text) -> Option<usize> {
    name.initials
        .iter()
        .map(|&(position, _)| position)
        .find(|&position| {
            name.chars()
                .get(position..position + query.len())
                .is_some_and(|part| part == query)
        })
}

fn initials(query: &[char], name: &Text) -> Option<usize> {
    if query.len() > name.initials.len() {
        return None;
    }
    for start in 0..=name.initials.len() - query.len() {
        let matches = name.initials[start..start + query.len()]
            .iter()
            .zip(query)
            .all(|((_, initial), wanted)| initial == wanted);
        if matches {
            return Some(name.initials[start].0);
        }
    }
    None
}

fn substring(query: &[char], name: &[char]) -> Option<usize> {
    if query.len() > name.len() {
        return None;
    }
    name.windows(query.len()).position(|part| part == query)
}

#[derive(Clone, Copy)]
struct Alignment {
    start: usize,
    span: usize,
    word_starts: usize,
}

fn subsequence(query: &[char], name: &Text) -> Option<Alignment> {
    let (&first, rest) = query.split_first()?;
    let mut best: Option<(u32, usize, Alignment)> = None;
    for start in 0..name.chars().len() {
        if name.chars().len() - start < query.len() {
            break;
        }
        if name.chars()[start] != first {
            continue;
        }
        let mut at = start;
        let mut word_starts = usize::from(name.word_start(start));
        let mut found = true;
        for wanted in rest {
            at += 1;
            while at < name.chars().len() && name.chars()[at] != *wanted {
                at += 1;
            }
            if at == name.chars().len() {
                found = false;
                break;
            }
            if name.word_start(at) {
                word_starts += 1;
            }
        }
        if !found {
            continue;
        }
        let alignment = Alignment {
            start,
            span: at - start + 1,
            word_starts,
        };
        let quality = scaled(COMPACT_MAX, query.len(), alignment.span)
            + scaled(WORD_START_MAX, word_starts, query.len())
            + inverted(SUBSEQUENCE_POSITION_MAX, start, POSITION_CAP);
        let replace = match best {
            None => true,
            Some((best_quality, best_start, _)) => {
                quality > best_quality || (quality == best_quality && start < best_start)
            }
        };
        if replace {
            best = Some((quality, start, alignment));
        }
    }
    best.map(|(_, _, alignment)| alignment)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tier(score: u32) -> u32 {
        score / TIER_SIZE
    }

    #[test]
    fn empty_and_blank_queries_match_everything_with_no_score() {
        for query in ["", "   ", "\t"] {
            assert_eq!(score(query, "Steam"), Some(0));
            assert_eq!(score(query, ""), Some(0));
        }
    }

    #[test]
    fn case_is_ignored_in_ascii_and_unicode() {
        assert!(score("steam", "Steam").is_some());
        assert!(score("STEAM", "Steam").is_some());
        assert!(score("münchen", "München").is_some());
        assert!(score("élève", "Élève").is_some());
        assert!(score("i\u{307}", "İ").is_some());
    }

    #[test]
    fn exact_prefix_and_word_prefix_are_separate_tiers() {
        let exact = score("steam", "Steam").unwrap();
        let prefix = score("steam", "Steam Games").unwrap();
        let word = score("steam", "Valve Steam").unwrap();
        assert!(tier(exact) == EXACT);
        assert!(tier(prefix) == PREFIX);
        assert!(tier(word) == WORD_PREFIX);
        assert!(exact > prefix && prefix > word);
        assert_eq!(score("steam", "Settings"), None);
    }

    #[test]
    fn camel_case_and_punctuation_split_words() {
        let camel = score("ps", "PowerShell").unwrap();
        let dashed = score("shell", "Power-Shell").unwrap();
        let dotted = score("shell", "Power.Shell").unwrap();
        let underscored = score("shell", "Power_Shell").unwrap();
        assert!(tier(camel) == INITIALS);
        assert!(tier(dashed) == WORD_PREFIX);
        assert!(tier(dotted) == WORD_PREFIX);
        assert!(tier(underscored) == WORD_PREFIX);
    }

    #[test]
    fn initials_match_consecutive_words_from_any_word() {
        let visual = score("vsc", "Visual Studio Code").unwrap();
        let studio = score("sc", "Visual Studio Code").unwrap();
        assert!(tier(visual) == INITIALS);
        assert!(tier(studio) == INITIALS);
        assert!(visual > studio, "earlier initials score higher");
        assert_eq!(score("vsx", "Visual Studio Code"), None);
    }

    #[test]
    fn substring_and_subsequence_are_the_lowest_tiers() {
        let substring = score("pad", "Notepad++").unwrap();
        let subsequence = score("npd", "Notepad++").unwrap();
        assert!(tier(substring) == SUBSTRING);
        assert!(tier(subsequence) == SUBSEQUENCE);
        assert!(substring > subsequence);
        assert_eq!(score("xyz", "Notepad++"), None);
    }

    #[test]
    fn tiers_rank_in_order_with_real_app_names() {
        let query = "visual";
        let exact = score(query, "Visual").unwrap();
        let prefix = score(query, "Visual Studio Code").unwrap();
        let word = score(query, "Microsoft Visual Studio 2022").unwrap();
        assert!(exact > prefix && prefix > word);

        let initials = score("vsc", "Visual Studio Code").unwrap();
        let substring = score("udio", "Visual Studio Code").unwrap();
        let subsequence = score("vdo", "Visual Studio Code").unwrap();
        assert!(initials > substring && substring > subsequence);
    }

    #[test]
    fn within_a_tier_shorter_names_and_earlier_matches_win() {
        let short = score("note", "Notepad").unwrap();
        let long = score("note", "Notepad++").unwrap();
        assert!(short > long);

        let early = score("studio", "Visual Studio Code").unwrap();
        let late = score("studio", "Code Visual Studio").unwrap();
        assert!(early > late);
    }

    #[test]
    fn subsequences_prefer_compact_matches_and_word_starts() {
        let compact = score("npp", "Notepad Plus Plus").unwrap();
        let spread = score("npp", "Notepad Plus Plus with a very long tail").unwrap();
        assert!(compact > spread);

        let starts = score("npp", "Notepad Plus Plus").unwrap();
        let inside = score("npp", "xxxxxnx xxxpxxxpx").unwrap();
        assert!(starts > inside);
    }

    #[test]
    fn each_word_of_a_multi_word_query_must_match() {
        assert!(score("stu code", "Visual Studio Code").is_some());
        assert_eq!(score("stu zzz", "Visual Studio Code"), None);
        let together = score("stu code", "Visual Studio Code").unwrap();
        let studio = score("stu", "Visual Studio Code").unwrap();
        let code = score("code", "Visual Studio Code").unwrap();
        assert_eq!(together, studio.min(code));
    }

    #[test]
    fn a_contiguous_multi_word_match_keeps_its_stronger_tier() {
        let exact = score("visual studio code", "Visual Studio Code").unwrap();
        assert!(tier(exact) == EXACT);
        let prefix = score("visual studio", "Visual Studio Code").unwrap();
        assert!(tier(prefix) == PREFIX);
    }

    fn ordered<'a>(query: &str, names: &[&'a str]) -> Vec<(u32, &'a str)> {
        let mut scored: Vec<_> = names
            .iter()
            .filter_map(|name| score(query, name).map(|score| (score, *name)))
            .collect();
        scored.sort_by_key(|a| std::cmp::Reverse(a.0));
        scored
    }

    #[test]
    fn ordering_is_sensible_for_real_app_names() {
        let visual = ordered(
            "vsc",
            &[
                "Visual Studio Code",
                "Visual Studio 2022",
                "Steam",
                "Spotify",
                "Settings",
                "Snipping Tool",
                "PowerShell",
                "Windows PowerShell ISE",
                "Notepad",
                "Notepad++",
                "Command Prompt",
                "Calculator",
            ],
        );
        assert_eq!(
            visual.first().map(|(_, name)| *name),
            Some("Visual Studio Code")
        );

        let power = ordered("ps", &["PowerShell", "Windows PowerShell ISE", "Spotify"]);
        assert_eq!(power.first().map(|(_, name)| *name), Some("PowerShell"));
    }
}
