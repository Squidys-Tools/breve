//! The emoji picker's rules: which emoji it offers and in what tone, how a query finds them by
//! name, shortcode and CLDR keyword, and the sections it lists them in. How the arrows move through
//! them is [`grid`].

pub mod grid;

use std::collections::HashMap;

use emojis::{Group, SkinTone, UnicodeVersion};

/// Unicode's English CLDR annotations, from `scripts/gen-emoji-keywords.sh`: a glyph without
/// U+FE0F, a tab, then its keywords split by commas.
const KEYWORDS: &str = include_str!("keywords.txt");

/// The newest emoji offered. Windows 11's and current Linux desktops' emoji fonts draw these;
/// newer ones would be empty boxes.
const NEWEST: UnicodeVersion = UnicodeVersion::new(15, 1);

/// The skin tone emoji with tones are offered in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Default,
    Light,
    MediumLight,
    Medium,
    MediumDark,
    Dark,
}

impl Tone {
    pub const ALL: [Tone; 6] = [
        Tone::Default,
        Tone::Light,
        Tone::MediumLight,
        Tone::Medium,
        Tone::MediumDark,
        Tone::Dark,
    ];

    /// The tone `index` places into [`Tone::ALL`], the default past its end.
    pub fn at(index: usize) -> Tone {
        Tone::ALL.get(index).copied().unwrap_or_default()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn label(self) -> &'static str {
        match self {
            Tone::Default => "Yellow",
            Tone::Light => "Light",
            Tone::MediumLight => "Medium-light",
            Tone::Medium => "Medium",
            Tone::MediumDark => "Medium-dark",
            Tone::Dark => "Dark",
        }
    }

    fn skin(self) -> SkinTone {
        match self {
            Tone::Default => SkinTone::Default,
            Tone::Light => SkinTone::Light,
            Tone::MediumLight => SkinTone::MediumLight,
            Tone::Medium => SkinTone::Medium,
            Tone::MediumDark => SkinTone::MediumDark,
            Tone::Dark => SkinTone::Dark,
        }
    }
}

/// One emoji the picker offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Emoji {
    /// What is inserted: in the chosen tone, where the emoji has tones.
    pub glyph: &'static str,
    /// The emoji in its default tone, the saved name for how often it was picked, so changing
    /// the tone keeps that.
    pub id: &'static str,
    /// Its CLDR name, as the footer shows it.
    pub name: &'static str,
}

/// A heading in the picker, over the emoji under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Pinned,
    Frequent,
    Smileys,
    People,
    Animals,
    Food,
    Travel,
    Activities,
    Objects,
    Symbols,
    Flags,
    Results,
}

impl Section {
    pub fn label(self) -> &'static str {
        match self {
            Section::Pinned => "Pinned",
            Section::Frequent => "Frequently Used",
            Section::Smileys => "Smileys & Emotion",
            Section::People => "People & Body",
            Section::Animals => "Animals & Nature",
            Section::Food => "Food & Drink",
            Section::Travel => "Travel & Places",
            Section::Activities => "Activities",
            Section::Objects => "Objects",
            Section::Symbols => "Symbols",
            Section::Flags => "Flags",
            Section::Results => "Results",
        }
    }

    fn of(group: Group) -> Section {
        match group {
            Group::SmileysAndEmotion => Section::Smileys,
            Group::PeopleAndBody => Section::People,
            Group::AnimalsAndNature => Section::Animals,
            Group::FoodAndDrink => Section::Food,
            Group::TravelAndPlaces => Section::Travel,
            Group::Activities => Section::Activities,
            Group::Objects => Section::Objects,
            Group::Symbols => Section::Symbols,
            Group::Flags => Section::Flags,
        }
    }
}

/// A section and the emoji in it, as indexes into the [`Catalog`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub section: Section,
    pub emojis: Vec<usize>,
}

/// Every emoji offered, in CLDR order, and the words each is found by.
pub struct Catalog {
    emojis: Vec<Emoji>,
    sections: Vec<Section>,
    /// Each one's words, lowercase, split on spaces, colons, dashes and underscores.
    names: Vec<Vec<String>>,
    /// Its shortcodes whole, then their words.
    codes: Vec<Vec<String>>,
    shortcodes: Vec<Vec<String>>,
    /// Its CLDR keywords whole, then their words.
    phrases: Vec<Vec<String>>,
    keywords: Vec<Vec<String>>,
}

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| c.is_whitespace() || c == '_' || c == ':' || c == '-')
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
}

/// How well an emoji matches a query, best last. Every query word has to start a word of the
/// emoji's name, shortcodes or keywords; how it does sets the tier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
    /// Each word starts a word somewhere.
    Started,
    /// Each word is a whole word somewhere.
    Whole,
    /// Each word starts a word of the name.
    InName,
    /// Each word is a whole word of the name.
    WholeInName,
    /// The query is one of its keywords: "lol" for 😂.
    Keyword,
    /// The name starts with the query's first word, whole: "cat" for 🐱 "cat face".
    Leading,
    /// The query is its name or one of its shortcodes: "joy" for 😂.
    Exact,
}

impl Catalog {
    pub fn new(tone: Tone) -> Catalog {
        let keywords: HashMap<&str, &str> = (KEYWORDS.lines())
            .filter_map(|line| line.split_once('\t'))
            .collect();
        let offered = emojis::iter().filter(|emoji| emoji.unicode_version() <= NEWEST);
        let mut catalog = Catalog {
            emojis: Vec::new(),
            sections: Vec::new(),
            names: Vec::new(),
            codes: Vec::new(),
            shortcodes: Vec::new(),
            phrases: Vec::new(),
            keywords: Vec::new(),
        };
        for emoji in offered {
            let toned = emoji
                .with_skin_tone(tone.skin())
                .filter(|toned| toned.unicode_version() <= NEWEST)
                .unwrap_or(emoji);
            catalog.emojis.push(Emoji {
                glyph: toned.as_str(),
                id: emoji.as_str(),
                name: emoji.name(),
            });
            catalog.sections.push(Section::of(emoji.group()));
            catalog.names.push(words(emoji.name()).collect());
            let codes: Vec<String> = emoji.shortcodes().map(str::to_lowercase).collect();
            catalog
                .shortcodes
                .push(codes.iter().flat_map(|code| words(code)).collect());
            catalog.codes.push(codes);
            let phrases: Vec<String> = keywords
                .get(emoji.as_str().replace('\u{fe0f}', "").as_str())
                .map(|line| line.split(',').map(str::to_lowercase).collect())
                .unwrap_or_default();
            catalog
                .keywords
                .push(phrases.iter().flat_map(|phrase| words(phrase)).collect());
            catalog.phrases.push(phrases);
        }
        catalog
    }

    pub fn get(&self, at: usize) -> Option<&Emoji> {
        self.emojis.get(at)
    }

    /// Where the emoji whose default-tone glyph is `id` is.
    fn position(&self, id: &str) -> Option<usize> {
        self.emojis.iter().position(|emoji| emoji.id == id)
    }

    /// What the picker shows for `query`. With none, the `pinned` emoji (ids, in the order set),
    /// the first `frequent` of `used` (ids, most used first) and then every group; with one, the
    /// matches, best first, the more used first in a tier.
    pub fn listed(
        &self,
        query: &str,
        pinned: &[&str],
        used: &[&str],
        frequent: usize,
    ) -> Vec<Block> {
        let query: Vec<String> = words(query).collect();
        if query.is_empty() {
            return self.unqueried(pinned, &used[..frequent.min(used.len())]);
        }
        let usage: HashMap<&str, usize> = (used.iter().enumerate())
            .map(|(rank, id)| (*id, used.len() - rank))
            .collect();
        let mut ranked: Vec<(Tier, usize)> = (0..self.emojis.len())
            .filter_map(|at| Some((self.tier(&query, at)?, at)))
            .collect();
        // Matched by name, a shorter one is closer; a keyword match the name also starts with
        // (🥳 for "party") beats one only tagged. Stable: equal ones keep CLDR order, common first.
        ranked.sort_by_key(|&(tier, at)| {
            let used = usage.get(self.emojis[at].id).copied().unwrap_or(0);
            let named = query.iter().all(|wanted| {
                (self.names[at].iter()).any(|word| word.starts_with(wanted.as_str()))
            });
            let length = match tier {
                Tier::Exact | Tier::Leading | Tier::WholeInName | Tier::InName => {
                    self.names[at].len()
                }
                Tier::Keyword | Tier::Whole | Tier::Started => 0,
            };
            (
                std::cmp::Reverse(tier),
                std::cmp::Reverse(used),
                !named,
                length,
            )
        });
        let emojis: Vec<usize> = ranked.into_iter().map(|(_, at)| at).collect();
        if emojis.is_empty() {
            return Vec::new();
        }
        vec![Block {
            section: Section::Results,
            emojis,
        }]
    }

    fn unqueried(&self, pinned: &[&str], frequent: &[&str]) -> Vec<Block> {
        let mut blocks = Vec::new();
        for (section, ids) in [(Section::Pinned, pinned), (Section::Frequent, frequent)] {
            let emojis: Vec<usize> = ids.iter().filter_map(|id| self.position(id)).collect();
            if !emojis.is_empty() {
                blocks.push(Block { section, emojis });
            }
        }
        for (at, section) in self.sections.iter().enumerate() {
            match blocks.last_mut() {
                Some(block) if block.section == *section => block.emojis.push(at),
                Some(_) | None => blocks.push(Block {
                    section: *section,
                    emojis: vec![at],
                }),
            }
        }
        blocks
    }

    /// How the emoji at `at` matches `query`, if every word of it does.
    fn tier(&self, query: &[String], at: usize) -> Option<Tier> {
        let name = &self.names[at];
        let whole = |words: &[String], wanted: &String| words.contains(wanted);
        let starts = |words: &[String], wanted: &String| {
            words.iter().any(|word| word.starts_with(wanted.as_str()))
        };
        let everywhere = [name, &self.shortcodes[at], &self.keywords[at]];
        let started = |wanted: &String| everywhere.iter().any(|words| starts(words, wanted));
        if !query.iter().all(started) {
            return None;
        }
        let in_name = query.iter().all(|wanted| starts(name, wanted));
        let tier = if name.as_slice() == query || self.codes[at].contains(&query.join("_")) {
            Tier::Exact
        } else if in_name && name.first() == query.first() {
            Tier::Leading
        } else if self.phrases[at].contains(&query.join(" ")) {
            Tier::Keyword
        } else if query.iter().all(|wanted| whole(name, wanted)) {
            Tier::WholeInName
        } else if in_name {
            Tier::InName
        } else if query
            .iter()
            .all(|wanted| everywhere.iter().any(|words| whole(words, wanted)))
        {
            Tier::Whole
        } else {
            Tier::Started
        };
        Some(tier)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glyphs(catalog: &Catalog, blocks: &[Block]) -> Vec<&'static str> {
        blocks
            .iter()
            .flat_map(|block| block.emojis.iter())
            .map(|&at| catalog.emojis[at].glyph)
            .collect()
    }

    #[test]
    fn an_empty_query_lists_the_frequent_then_every_group_in_order() {
        let catalog = Catalog::new(Tone::Default);
        let blocks = catalog.listed("  ", &["🎉"], &["🍕", "not an emoji", "😀"], 2);
        let sections: Vec<Section> = blocks.iter().map(|block| block.section).collect();
        assert_eq!(
            sections,
            [
                Section::Pinned,
                Section::Frequent,
                Section::Smileys,
                Section::People,
                Section::Animals,
                Section::Food,
                Section::Travel,
                Section::Activities,
                Section::Objects,
                Section::Symbols,
                Section::Flags,
            ]
        );
        assert_eq!(glyphs(&catalog, &blocks[..1]), ["🎉"]);
        // Only the first two used, and only those the catalog has.
        assert_eq!(glyphs(&catalog, &blocks[1..2]), ["🍕"]);
        assert_eq!(catalog.emojis[blocks[2].emojis[0]].glyph, "😀");
        let listed: usize = blocks[2..].iter().map(|block| block.emojis.len()).sum();
        assert_eq!(listed, catalog.emojis.len());
    }

    #[test]
    fn nothing_used_yet_has_no_frequent_section() {
        let catalog = Catalog::new(Tone::Default);
        assert_eq!(
            catalog.listed("", &[], &[], 24)[0].section,
            Section::Smileys
        );
    }

    #[test]
    fn emoji_newer_than_the_fonts_are_left_out() {
        let catalog = Catalog::new(Tone::Default);
        assert!(catalog.emojis.iter().any(|emoji| emoji.glyph == "🫨"));
        // Emoji 16.0's face with bags under the eyes.
        assert!(
            catalog
                .emojis
                .iter()
                .all(|emoji| emoji.glyph != "\u{1fae9}")
        );
    }

    #[test]
    fn a_tone_applies_where_an_emoji_has_tones_and_keeps_its_id() {
        let catalog = Catalog::new(Tone::Dark);
        let wave = (catalog.emojis.iter())
            .find(|emoji| emoji.id == "👋")
            .unwrap();
        assert_eq!(wave.glyph, "👋🏿");
        assert_eq!(wave.name, "waving hand");
        let smile = (catalog.emojis.iter())
            .find(|emoji| emoji.id == "😀")
            .unwrap();
        assert_eq!(smile.glyph, "😀");
        let frequent = catalog.listed("", &[], &["👋"], 24);
        assert_eq!(glyphs(&catalog, &frequent[..1]), ["👋🏿"]);
    }

    #[test]
    fn the_whole_name_ranks_before_a_name_that_starts_with_it_then_other_words() {
        let catalog = Catalog::new(Tone::Default);
        let found = glyphs(&catalog, &catalog.listed("cat", &[], &[], 24));
        assert_eq!(found[0], "🐈");
        assert_eq!(found[1], "🐱");
        assert!(found.contains(&"😺"));
        // Words start with the query; "cat" inside "education" is no match.
        assert!(!found.contains(&"🧑‍🏫"));
    }

    #[test]
    fn every_word_has_to_match_and_shortcodes_find_what_names_miss() {
        let catalog = Catalog::new(Tone::Default);
        let found = glyphs(&catalog, &catalog.listed("red heart", &[], &[], 24));
        assert_eq!(found[0], "❤️");
        assert!(!found.contains(&"💙"));
        // A whole shortcode is as good as the whole name: :heart: is the red heart.
        let found = glyphs(&catalog, &catalog.listed("heart", &[], &[], 24));
        assert_eq!(found[0], "❤️");
        // A whole word beats the start of one: joy before joystick.
        let found = glyphs(&catalog, &catalog.listed("JOY", &[], &[], 24));
        assert_eq!(found[0], "😂");
        // 😄 is "grinning face with smiling eyes"; only its shortcode says "smile".
        let found = glyphs(&catalog, &catalog.listed("smile", &[], &[], 24));
        assert!(found.contains(&"😄"));
        // Name matches come before shortcode-only ones.
        let found = glyphs(&catalog, &catalog.listed("smil", &[], &[], 24));
        assert!(
            catalog.emojis[catalog.position(found[0]).unwrap()]
                .name
                .contains("smil")
        );
    }

    #[test]
    fn cldr_keywords_find_what_names_and_shortcodes_miss() {
        let catalog = Catalog::new(Tone::Default);
        let found = glyphs(&catalog, &catalog.listed("lol", &[], &[], 24));
        assert!(found[..5].contains(&"😂"), "{found:?}");
        let found = glyphs(&catalog, &catalog.listed("party", &[], &[], 24));
        assert!(found[..3].contains(&"🎉"), "{found:?}");
        assert!(found[..3].contains(&"🥳"), "{found:?}");
        let found = glyphs(&catalog, &catalog.listed("love", &[], &[], 24));
        assert!(found.contains(&"❤️"));
        // A keyword never outranks the name: "cat" stays 🐈 first.
        let found = glyphs(&catalog, &catalog.listed("cat", &[], &[], 24));
        assert_eq!(found[0], "🐈");
    }

    #[test]
    fn use_breaks_ties_but_never_lifts_a_tier() {
        let catalog = Catalog::new(Tone::Default);
        let found = glyphs(&catalog, &catalog.listed("lol", &[], &["😹"], 24));
        assert_eq!(found[0], "😹");
        // 🐱's shortcode is :cat:, as exact as 🐈's name; 😹 only starts with it.
        let found = glyphs(&catalog, &catalog.listed("cat", &[], &["😹"], 24));
        assert_eq!(found[..3], ["🐈", "🐱", "😹"]);
    }

    #[test]
    fn a_query_nothing_matches_lists_nothing() {
        let catalog = Catalog::new(Tone::Default);
        assert!(catalog.listed("qqqzzz", &[], &[], 24).is_empty());
    }

    #[test]
    fn tones_cycle_through_their_labels() {
        assert_eq!(Tone::at(0), Tone::Default);
        assert_eq!(Tone::at(5), Tone::Dark);
        assert_eq!(Tone::at(9), Tone::Default);
        assert_eq!(Tone::Medium.label(), "Medium");
    }
}
