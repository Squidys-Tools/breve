//! Which entries the launcher lists: sections for an empty query, ranked results for a search.

use std::cmp::Ordering;
use std::collections::HashMap;

use super::bindings::{Bindings, alias_of};
use super::favorites::Favorites;
use super::frecency::Frecency;
use super::matcher::{INTRA_TIER_MAX, Query, TIER_SIZE, Text, score_alias, score_text};
use super::{Entry, Kind};

const FULL_BOOST_SCORE: f64 = 100.0;
const FREQUENCY_BOOST_MAX: u32 = 4_000_000;
const FAVORITE_BOOST: u32 = 200_000;

const _: () = assert!(INTRA_TIER_MAX + FREQUENCY_BOOST_MAX + FAVORITE_BOOST < TIER_SIZE);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    /// The calculator's answer to the query, above everything else.
    Calculator,
    Favorites,
    Applications,
    Commands,
    Results,
    /// What file search found, under everything else. Its rows are kept apart from the entries.
    Files,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub section: Section,
    pub index: usize,
}

/// The section an entry of `kind` is listed under before a search.
fn section_of(kind: Kind) -> Section {
    match kind {
        Kind::App => Section::Applications,
        Kind::Command | Kind::Page => Section::Commands,
        Kind::File => Section::Files,
    }
}

pub fn section_label(section: Section) -> &'static str {
    match section {
        Section::Favorites => "Favorites",
        Section::Applications => "Applications",
        Section::Commands => "Commands",
        Section::Results => "Results",
        Section::Files => "Files",
        Section::Calculator => "Calculator",
    }
}

/// Lowercase names and the entry facts listing needs, reused until the index changes.
pub struct Prepared {
    entries: Vec<PreparedEntry>,
    names: Vec<Text>,
}

struct PreparedEntry {
    id: String,
    kind: Kind,
    name_length: usize,
}

impl Prepared {
    pub fn new(entries: &[Entry]) -> Prepared {
        let prepared_entries: Vec<PreparedEntry> = entries
            .iter()
            .map(|entry| PreparedEntry {
                id: entry.id.clone(),
                kind: entry.kind,
                name_length: entry.name.chars().count(),
            })
            .collect();
        let names = entries.iter().map(|entry| Text::new(&entry.name)).collect();
        Prepared {
            entries: prepared_entries,
            names,
        }
    }

    pub fn listed(
        &self,
        query: &str,
        favorites: &Favorites,
        frecency: &Frecency,
        bindings: &Bindings,
        now: u64,
        limit: usize,
    ) -> Vec<Row> {
        if limit == 0 {
            return Vec::new();
        }
        if query.trim().is_empty() {
            self.unqueried(favorites, limit)
        } else {
            self.results(query, favorites, frecency, bindings, now, limit)
        }
    }

    fn unqueried(&self, favorites: &Favorites, limit: usize) -> Vec<Row> {
        let mut positions = HashMap::with_capacity(self.entries.len());
        for (index, entry) in self.entries.iter().enumerate() {
            positions.entry(entry.id.as_str()).or_insert(index);
        }
        let mut rows = Vec::with_capacity(limit.min(self.entries.len()));
        for id in favorites.ids() {
            if rows.len() == limit {
                return rows;
            }
            if let Some(&index) = positions.get(id.as_str()) {
                rows.push(Row {
                    section: Section::Favorites,
                    index,
                });
            }
        }
        for section in [Section::Applications, Section::Commands] {
            if rows.len() == limit {
                return rows;
            }
            let mut indexes: Vec<usize> = self
                .entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| section_of(entry.kind) == section)
                .filter(|(_, entry)| !favorites.contains(&entry.id))
                .map(|(index, _)| index)
                .collect();
            indexes.sort_by(|&a, &b| self.compare_names(a, b));
            for index in indexes {
                if rows.len() == limit {
                    return rows;
                }
                rows.push(Row { section, index });
            }
        }
        rows
    }

    fn results(
        &self,
        query: &str,
        favorites: &Favorites,
        frecency: &Frecency,
        bindings: &Bindings,
        now: u64,
        limit: usize,
    ) -> Vec<Row> {
        let alias = alias_of(query);
        let query = Query::new(query);
        let mut ranked: Vec<Ranked> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                let named = score_text(&query, &self.names[index]);
                let by_alias = (bindings.find(&entry.id, &alias))
                    .map(|found| score_alias(found, entry.name_length));
                let score = named.max(by_alias)?;
                let mut boost = frequency_boost(frecency.score(&entry.id, now));
                if favorites.contains(&entry.id) {
                    boost += FAVORITE_BOOST;
                }
                Some(Ranked {
                    index,
                    tier: score / TIER_SIZE,
                    total: score + boost,
                })
            })
            .collect();
        ranked.sort_by(|a, b| self.compare_ranked(a, b));
        ranked
            .into_iter()
            .take(limit)
            .map(|ranked| Row {
                section: Section::Results,
                index: ranked.index,
            })
            .collect()
    }

    fn compare_names(&self, a: usize, b: usize) -> Ordering {
        self.names[a]
            .chars()
            .cmp(self.names[b].chars())
            .then_with(|| self.entries[a].id.cmp(&self.entries[b].id))
            .then_with(|| a.cmp(&b))
    }

    fn compare_ranked(&self, a: &Ranked, b: &Ranked) -> Ordering {
        b.tier
            .cmp(&a.tier)
            .then_with(|| b.total.cmp(&a.total))
            .then_with(|| {
                self.entries[a.index]
                    .name_length
                    .cmp(&self.entries[b.index].name_length)
            })
            .then_with(|| self.names[a.index].chars().cmp(self.names[b.index].chars()))
            .then_with(|| self.entries[a.index].id.cmp(&self.entries[b.index].id))
            .then_with(|| a.index.cmp(&b.index))
    }
}

struct Ranked {
    index: usize,
    tier: u32,
    total: u32,
}

fn frequency_boost(score: f64) -> u32 {
    if score <= 0.0 {
        return 0;
    }
    (score.min(FULL_BOOST_SCORE) / FULL_BOOST_SCORE * f64::from(FREQUENCY_BOOST_MAX)) as u32
}

/// The rows a launcher shows for `query`, as indexes into `entries`. This prepares each call;
/// keep a [`Prepared`] beside the index when it is used for every keystroke.
#[cfg(any(test, feature = "test-support"))]
pub fn listed(
    entries: &[Entry],
    query: &str,
    favorites: &Favorites,
    frecency: &Frecency,
    now: u64,
    limit: usize,
) -> Vec<Row> {
    let bindings = Bindings::default();
    Prepared::new(entries).listed(query, favorites, frecency, &bindings, now, limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    fn entry(id: &str, name: &str, kind: Kind) -> Entry {
        Entry {
            id: id.into(),
            name: name.into(),
            kind,
            path: None,
            quick: Vec::new(),
        }
    }

    fn app(id: &str, name: &str) -> Entry {
        entry(id, name, Kind::App)
    }

    fn command(id: &str, name: &str) -> Entry {
        entry(id, name, Kind::Command)
    }

    fn rows(
        entries: &[Entry],
        query: &str,
        favorites: &Favorites,
        frecency: &Frecency,
        limit: usize,
    ) -> Vec<(Section, String)> {
        listed(entries, query, favorites, frecency, NOW, limit)
            .into_iter()
            .map(|row| (row.section, entries[row.index].id.clone()))
            .collect()
    }

    #[test]
    fn section_labels_are_the_list_headings() {
        assert_eq!(section_label(Section::Favorites), "Favorites");
        assert_eq!(section_label(Section::Applications), "Applications");
        assert_eq!(section_label(Section::Commands), "Commands");
        assert_eq!(section_label(Section::Results), "Results");
    }

    #[test]
    fn an_empty_query_lists_favorites_apps_then_commands() {
        let entries = vec![
            app("app-z", "Zeta"),
            command("cmd-z", "Zed"),
            app("app-a", "Alpha"),
            command("cmd-a", "Aardvark"),
            app("app-v", "Visual Studio Code"),
            app("app-n", "Notepad"),
            entry("page-e", "Emojis", Kind::Page),
        ];
        let mut favorites = Favorites::default();
        favorites.add("app-v");
        favorites.add("cmd-z");
        favorites.add("missing");
        let got = rows(&entries, "  ", &favorites, &Frecency::default(), 50);
        assert_eq!(
            got,
            vec![
                (Section::Favorites, "app-v".into()),
                (Section::Favorites, "cmd-z".into()),
                (Section::Applications, "app-a".into()),
                (Section::Applications, "app-n".into()),
                (Section::Applications, "app-z".into()),
                (Section::Commands, "cmd-a".into()),
                (Section::Commands, "page-e".into()),
            ]
        );
    }

    #[test]
    fn applications_sort_case_insensitively_and_tie_by_id() {
        let entries = vec![
            entry("b", "notepad", Kind::App),
            entry("a", "Notepad", Kind::App),
            app("c", "Calculator"),
        ];
        let got = rows(
            &entries,
            "",
            &Favorites::default(),
            &Frecency::default(),
            50,
        );
        assert_eq!(
            got,
            vec![
                (Section::Applications, "c".into()),
                (Section::Applications, "a".into()),
                (Section::Applications, "b".into()),
            ]
        );
    }

    #[test]
    fn a_frequently_launched_entry_beats_an_unused_equal_match() {
        let entries = vec![app("cold", "Notes"), app("warm", "Notes")];
        let mut frecency = Frecency::default();
        for _ in 0..10 {
            frecency.record("warm", NOW);
        }
        let got = rows(&entries, "notes", &Favorites::default(), &frecency, 50);
        assert_eq!(
            got,
            vec![
                (Section::Results, "warm".into()),
                (Section::Results, "cold".into()),
            ]
        );
    }

    #[test]
    fn frequency_boost_is_capped_at_the_full_boost_score() {
        assert_eq!(frequency_boost(0.0), 0);
        assert_eq!(frequency_boost(FULL_BOOST_SCORE), FREQUENCY_BOOST_MAX);
        assert_eq!(frequency_boost(FULL_BOOST_SCORE * 2.0), FREQUENCY_BOOST_MAX);
    }

    #[test]
    fn frecency_and_favorites_can_close_a_small_gap_in_one_tier() {
        let entries = vec![app("short", "Alpha!"), app("long", "Alpha!!")];
        let mut frecency = Frecency::default();
        frecency.record("long", NOW);
        let got = rows(&entries, "alpha", &Favorites::default(), &frecency, 50);
        assert_eq!(got[0], (Section::Results, "long".into()));

        let mut favorites = Favorites::default();
        favorites.add("long");
        let got = rows(&entries, "alpha", &favorites, &Frecency::default(), 50);
        assert_eq!(got[0], (Section::Results, "long".into()));
    }

    #[test]
    fn frecency_cannot_pull_a_lower_tier_above_a_higher_one() {
        let entries = vec![app("exact", "Note"), app("prefix", "Notebook")];
        let mut frecency = Frecency::default();
        for _ in 0..100 {
            frecency.record("prefix", NOW);
        }
        let got = rows(&entries, "note", &Favorites::default(), &frecency, 50);
        assert_eq!(got[0], (Section::Results, "exact".into()));
    }

    #[test]
    fn initials_put_visual_studio_code_first() {
        let entries = vec![
            app("vs2022", "Visual Studio 2022"),
            app("steam", "Steam"),
            app("spotify", "Spotify"),
            app("settings", "Settings"),
            app("snipping", "Snipping Tool"),
            app("powershell", "PowerShell"),
            app("ise", "Windows PowerShell ISE"),
            app("notepad", "Notepad"),
            app("notepad++", "Notepad++"),
            app("cmd", "Command Prompt"),
            app("calculator", "Calculator"),
            app("vsc", "Visual Studio Code"),
        ];
        let got = rows(
            &entries,
            "vsc",
            &Favorites::default(),
            &Frecency::default(),
            50,
        );
        assert_eq!(got[0], (Section::Results, "vsc".into()));
    }

    #[test]
    fn an_alias_puts_its_entry_above_every_name_and_its_start_among_them() {
        let entries = vec![
            app("g", "G"),
            app("gimp", "Gimp"),
            command("clipboard", "Clipboard History"),
        ];
        let mut bindings = Bindings::default();
        bindings.set_alias("clipboard", "Clipboard History", "gi");
        let got = |query: &str| -> Vec<String> {
            let (favorites, frecency) = (Favorites::default(), Frecency::default());
            (Prepared::new(&entries).listed(query, &favorites, &frecency, &bindings, NOW, 9))
                .iter()
                .map(|row| entries[row.index].id.clone())
                .collect()
        };
        assert_eq!(got("GI"), ["clipboard", "gimp"]);
        assert_eq!(got("g"), ["g", "gimp", "clipboard"]);
        assert_eq!(got("gim"), ["gimp"]);
        assert_eq!(got("history"), ["clipboard"]);
    }

    #[test]
    fn results_are_limited_and_deterministic() {
        let entries = vec![
            app("b", "Alpha"),
            app("a", "Alpha"),
            app("c", "Alphabet"),
            app("d", "Alphabetical"),
        ];
        let frecency = Frecency::default();
        let favorites = Favorites::default();
        let got = rows(&entries, "alpha", &favorites, &frecency, 2);
        assert_eq!(got.len(), 2);
        let all = rows(&entries, "alpha", &favorites, &frecency, 50);
        let again = rows(&entries, "alpha", &favorites, &frecency, 50);
        assert_eq!(all, again);
    }

    #[test]
    fn prepared_and_one_shot_listing_agree() {
        let entries = vec![
            app("vsc", "Visual Studio Code"),
            app("note", "Notepad"),
            command("settings", "Open settings"),
        ];
        let favorites = Favorites::default();
        let frecency = Frecency::default();
        for query in ["", "vsc", "note"] {
            assert_eq!(
                listed(&entries, query, &favorites, &frecency, NOW, 20),
                Prepared::new(&entries).listed(
                    query,
                    &favorites,
                    &frecency,
                    &Bindings::default(),
                    NOW,
                    20
                )
            );
        }
    }
}
