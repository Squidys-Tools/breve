//! Which entries the launcher lists: sections for an empty query, ranked results for a search.

use std::cmp::Ordering;
use std::collections::HashMap;

use super::bindings::{Bindings, alias_of};
use super::favorites::Favorites;
use super::frecency::Frecency;
use super::matcher::{Band, Query, Text, band, score_alias, score_text};
use super::{Entry, Kind};

/// The entries listed under Frequently Used before a search.
const FREQUENT: usize = 5;
/// What being a favorite adds to an entry's frecency in a search.
const FAVORITE_WEIGHT: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    /// The calculator's answer to the query, above everything else.
    Calculator,
    Favorites,
    /// What was opened most often and lately, before a search.
    Frequent,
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
        Section::Frequent => "Frequently Used",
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
            self.unqueried(favorites, frecency, now, limit)
        } else {
            self.results(query, favorites, frecency, bindings, now, limit)
        }
    }

    fn unqueried(
        &self,
        favorites: &Favorites,
        frecency: &Frecency,
        now: u64,
        limit: usize,
    ) -> Vec<Row> {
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
        // The history keeps what was since uninstalled, so take the first that are still listed.
        let frequent: Vec<usize> = (frecency.top(now, usize::MAX).iter())
            .filter(|id| !favorites.contains(id))
            .filter_map(|id| positions.get(id.as_str()).copied())
            .take(FREQUENT)
            .collect();
        rows.extend(
            (frequent.iter().take(limit - rows.len())).map(|&index| Row {
                section: Section::Frequent,
                index,
            }),
        );
        for section in [Section::Applications, Section::Commands] {
            if rows.len() == limit {
                return rows;
            }
            let mut indexes: Vec<usize> = self
                .entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| section_of(entry.kind) == section)
                .filter(|(index, entry)| {
                    !favorites.contains(&entry.id) && !frequent.contains(index)
                })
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
                let mut weight = frecency.score(&entry.id, now);
                if favorites.contains(&entry.id) {
                    weight += FAVORITE_WEIGHT;
                }
                Some(Ranked {
                    index,
                    band: band(score),
                    weight,
                    score,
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
        b.band
            .cmp(&a.band)
            .then_with(|| b.weight.total_cmp(&a.weight))
            .then_with(|| b.score.cmp(&a.score))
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
    band: Band,
    weight: f64,
    score: u32,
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
mod tests;
