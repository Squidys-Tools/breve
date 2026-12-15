//! The emoji picker's rules: which emoji it offers and in what tone, how a query finds them, and
//! the sections it lists them in. How the arrows move through them is [`grid`].

pub mod grid;

use emojis::{Group, SkinTone, UnicodeVersion};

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
    /// Lowercase, split on spaces, colons and underscores: the name's words, then the shortcodes'.
    names: Vec<Vec<String>>,
    shortcodes: Vec<Vec<String>>,
    /// The shortcodes whole, lowercase.
    codes: Vec<Vec<String>>,
}

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| c.is_whitespace() || c == '_' || c == ':' || c == '-')
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
}

impl Catalog {
    pub fn new(tone: Tone) -> Catalog {
        let offered = emojis::iter().filter(|emoji| emoji.unicode_version() <= NEWEST);
        let mut catalog = Catalog {
            emojis: Vec::new(),
            sections: Vec::new(),
            names: Vec::new(),
            shortcodes: Vec::new(),
            codes: Vec::new(),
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
            catalog
                .shortcodes
                .push(emoji.shortcodes().flat_map(words).collect());
            catalog
                .codes
                .push(emoji.shortcodes().map(str::to_lowercase).collect());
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

    /// What the picker shows for `query`: with none, the `frequent` emoji (ids, most used first)
    /// and then every group; with one, the matches, best first.
    pub fn listed(&self, query: &str, frequent: &[&str]) -> Vec<Block> {
        let query: Vec<String> = words(query).collect();
        if query.is_empty() {
            return self.unqueried(frequent);
        }
        let mut ranked: Vec<(u32, usize)> = (0..self.emojis.len())
            .filter_map(|at| Some((self.score(&query, at)?, at)))
            .collect();
        // Shorter names are closer matches. Stable: equal ones keep CLDR order, common first.
        ranked.sort_by_key(|&(score, at)| (std::cmp::Reverse(score), self.names[at].len()));
        let emojis: Vec<usize> = ranked.into_iter().map(|(_, at)| at).collect();
        if emojis.is_empty() {
            return Vec::new();
        }
        vec![Block {
            section: Section::Results,
            emojis,
        }]
    }

    fn unqueried(&self, frequent: &[&str]) -> Vec<Block> {
        let mut blocks = Vec::new();
        let frequent: Vec<usize> = frequent.iter().filter_map(|id| self.position(id)).collect();
        if !frequent.is_empty() {
            blocks.push(Block {
                section: Section::Frequent,
                emojis: frequent,
            });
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

    /// How well every word of `query` matches the emoji at `at`; None if one doesn't. A word
    /// matches a word of the name or a shortcode that is it or starts with it: the whole name or a
    /// whole shortcode is best, then whole words, then the name's over a shortcode's, then a name
    /// led by the query.
    fn score(&self, query: &[String], at: usize) -> Option<u32> {
        let name = &self.names[at];
        if name.as_slice() == query || self.codes[at].contains(&query.join("_")) {
            return Some(u32::MAX);
        }
        let shortcodes = &self.shortcodes[at];
        let has = |words: &[String], wanted: &str| words.iter().any(|word| word == wanted);
        let starts =
            |words: &[String], wanted: &str| words.iter().any(|word| word.starts_with(wanted));
        let mut score = 0;
        for wanted in query {
            score += if has(name, wanted) || has(shortcodes, wanted) {
                3
            } else if starts(name, wanted) {
                2
            } else if starts(shortcodes, wanted) {
                1
            } else {
                return None;
            };
        }
        let leads = name
            .iter()
            .zip(query)
            .all(|(word, wanted)| word.starts_with(wanted.as_str()));
        Some(2 * score + u32::from(leads))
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
        let blocks = catalog.listed("  ", &["🍕", "not an emoji", "😀"]);
        let sections: Vec<Section> = blocks.iter().map(|block| block.section).collect();
        assert_eq!(
            sections,
            [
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
        assert_eq!(glyphs(&catalog, &blocks[..1]), ["🍕", "😀"]);
        assert_eq!(catalog.emojis[blocks[1].emojis[0]].glyph, "😀");
        let listed: usize = blocks[1..].iter().map(|block| block.emojis.len()).sum();
        assert_eq!(listed, catalog.emojis.len());
    }

    #[test]
    fn nothing_used_yet_has_no_frequent_section() {
        let catalog = Catalog::new(Tone::Default);
        assert_eq!(catalog.listed("", &[])[0].section, Section::Smileys);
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
        let frequent = catalog.listed("", &["👋"]);
        assert_eq!(glyphs(&catalog, &frequent[..1]), ["👋🏿"]);
    }

    #[test]
    fn the_whole_name_ranks_before_a_name_that_starts_with_it_then_other_words() {
        let catalog = Catalog::new(Tone::Default);
        let found = glyphs(&catalog, &catalog.listed("cat", &[]));
        assert_eq!(found[0], "🐈");
        assert_eq!(found[1], "🐱");
        assert!(found.contains(&"😺"));
        // Words start with the query; "cat" inside "education" is no match.
        assert!(!found.contains(&"🧑‍🏫"));
    }

    #[test]
    fn every_word_has_to_match_and_shortcodes_find_what_names_miss() {
        let catalog = Catalog::new(Tone::Default);
        let found = glyphs(&catalog, &catalog.listed("red heart", &[]));
        assert_eq!(found[0], "❤️");
        assert!(!found.contains(&"💙"));
        // A whole shortcode is as good as the whole name: :heart: is the red heart.
        let found = glyphs(&catalog, &catalog.listed("heart", &[]));
        assert_eq!(found[0], "❤️");
        // A whole word beats the start of one: joy before joystick.
        let found = glyphs(&catalog, &catalog.listed("JOY", &[]));
        assert_eq!(found[0], "😂");
        // 😄 is "grinning face with smiling eyes"; only its shortcode says "smile".
        let found = glyphs(&catalog, &catalog.listed("smile", &[]));
        assert!(found.contains(&"😄"));
        // Name matches come before shortcode-only ones.
        let found = glyphs(&catalog, &catalog.listed("smil", &[]));
        assert!(
            catalog.emojis[catalog.position(found[0]).unwrap()]
                .name
                .contains("smil")
        );
    }

    #[test]
    fn a_query_nothing_matches_lists_nothing() {
        let catalog = Catalog::new(Tone::Default);
        assert!(catalog.listed("qqqzzz", &[]).is_empty());
    }

    #[test]
    fn tones_cycle_through_their_labels() {
        assert_eq!(Tone::at(0), Tone::Default);
        assert_eq!(Tone::at(5), Tone::Dark);
        assert_eq!(Tone::at(9), Tone::Default);
        assert_eq!(Tone::Medium.label(), "Medium");
    }
}
