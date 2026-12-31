//! Searching: the best `limit` entries for a query. Names are kept best ranked first, so each pass
//! reads them in order and stops where nothing further on could beat what it has. The passes go
//! from the best fit to the worst: names starting with the query, then a word inside them, then
//! the middle of a word, then the folders above, and last, with little found, initials and typos.

mod best;
mod loose;
mod passes;
#[cfg(test)]
mod tests;

use std::ops::Range;

use rayon::prelude::*;

use crate::base::Base;
use crate::builder::FOLDER;
use crate::cover::Cover;
use crate::grams::{self, Anchor, BLOCK};
use crate::index::{Added, EntryId, Index};
use crate::query::{Only, Query, Where, Word, is_wild};
use crate::score;
use best::{Best, Blocks};

/// With this many found as typed, nobody is helped by names with typos.
const ENOUGH: usize = 8;

/// How the query's words fit one name.
struct Fit {
    /// The costs of the words that are in the name, added up.
    sum: u32,
    /// One bit for each word that isn't.
    missing: u32,
}

struct Search<'a> {
    index: &'a Index,
    base: Base<'a>,
    query: &'a Query,
    /// The words looked for in names, and with more than one, the folders each has in the path.
    words: Vec<&'a Word>,
    covers: Vec<Cover>,
    /// Folders the entry must be under, and those it must not.
    within: Vec<Cover>,
    without: Vec<Cover>,
}

impl Index {
    /// The best `limit` entries for `query`, best first.
    pub fn search(&self, query: &Query, limit: usize) -> Vec<EntryId> {
        if query.is_empty() || limit == 0 {
            return Vec::new();
        }
        let run = |query, forgiving| Search::new(self, query).run(limit, forgiving).into_sorted();
        let mut all = run(query, query.parted.is_none());
        if let Some(parted) = &query.parted {
            all.extend(run(parted, true));
            all.sort_unstable();
            if all.len() < ENOUGH.min(limit) {
                all.extend(run(query, true));
            }
        }
        let mut found = Vec::with_capacity(all.len());
        for (_, entry) in all {
            if found.len() < limit && !found.contains(&entry) {
                found.push(entry);
            }
        }
        found
    }
}

impl<'a> Search<'a> {
    fn new(index: &'a Index, query: &'a Query) -> Search<'a> {
        let base = index.base();
        let cover = |word: &Word| Cover::new(index, &base, word);
        let words: Vec<&Word> = (query.words.iter())
            .filter(|word| word.place == Where::NameOrPath)
            // More words than there are bits to tell them apart by add nothing.
            .take(32)
            .collect();
        Search {
            words,
            covers: Vec::new(),
            within: (query.words.iter())
                .filter(|word| word.place == Where::Path)
                .map(cover)
                .collect(),
            without: query.without.iter().map(cover).collect(),
            index,
            base,
            query,
        }
    }

    /// The same, knowing which folders have each word in their path.
    fn covered(&self) -> Search<'a> {
        let mut covered: Vec<(&Word, Cover)> = (self.words.par_iter())
            .map(|&word| (word, Cover::new(self.index, &self.base, word)))
            .collect();
        // The word in the fewest paths first: once it isn't in the name, little is left to look at.
        covered.sort_by_key(|(_, cover)| cover.entries);
        let (words, covers) = covered.into_iter().unzip();
        Search {
            words,
            covers,
            within: self.within.clone(),
            without: self.without.clone(),
            ..*self
        }
    }

    /// With `forgiving`, names spelt like the words too when few have them.
    fn run(mut self, limit: usize, forgiving: bool) -> Best {
        let mut best = Best::new(limit);
        if self.words.len() < 2 {
            self.added(&mut best, Self::exactly);
            self.passes(&mut best);
        } else {
            self = self.several_words(&mut best);
        }
        if forgiving && best.len() < ENOUGH.min(limit) && !self.words.is_empty() {
            self.added(&mut best, Self::loosely);
            self.loose_names(&mut best);
        }
        best
    }

    /// The folder the entry with this place is in.
    #[inline]
    fn inside(&self, place: u32) -> u32 {
        let folder = (place & !FOLDER) as usize;
        match place & FOLDER {
            0 => place,
            _ => match self.base.folder_parent.get(folder) {
                Some(&parent) => parent,
                None => self.index.parent(folder as u32),
            },
        }
    }

    fn text(&self, name: usize) -> &'a [u8] {
        let base = self.base;
        base.text.get(base.text_span(name)).unwrap_or(&[])
    }

    /// How the words fit a name made of `letters`.
    fn fit(&self, letters: u64, text: &[u8], starts: impl Fn(usize) -> bool + Copy) -> Fit {
        let mut fit = Fit { sum: 0, missing: 0 };
        for (at, word) in self.words.iter().enumerate() {
            let cost = match word.letters & !letters {
                0 => score::cost(word, text, starts),
                _ => None,
            };
            match cost {
                Some(cost) => fit.sum += cost,
                None => fit.missing |= 1 << at,
            }
        }
        fit
    }

    fn fit_name(&self, name: usize) -> Fit {
        let base = self.base;
        let span = base.text_span(name);
        let letters = base.letters.get(name).copied().unwrap_or(u64::MAX);
        self.fit(letters, self.text(name), |at| {
            base.starts_word(span.start + at)
        })
    }

    /// The cost of an entry in `folder` whose name the words fit so: those not in the name must be
    /// in the path. None too when none is in the name, since then the folder is what was asked for.
    fn total(&self, fit: &Fit, folder: u32) -> Option<u32> {
        let count = self.words.len() as u32;
        if fit.missing == 0 {
            return Some(fit.sum / count.max(1));
        }
        let missing = fit.missing.count_ones();
        let covered = |(at, cover): (usize, &Cover)| {
            fit.missing >> at & 1 == 0 || cover.has(&self.base, folder)
        };
        (missing < count && self.covers.iter().enumerate().all(covered))
            .then(|| (fit.sum + missing * score::IN_PATH) / count)
    }

    /// Whether an entry at this place is one the filters ask for, its name aside.
    #[inline]
    fn admits(&self, place: u32) -> bool {
        let kind = match self.query.only {
            None => self.query.extensions.is_empty() || place & FOLDER == 0,
            Some(Only::Files) => place & FOLDER == 0,
            Some(Only::Folders) => place & FOLDER != 0,
        };
        if !kind || self.within.is_empty() && self.without.is_empty() {
            return kind;
        }
        let folder = self.inside(place);
        let has = |cover: &Cover| cover.has(&self.base, folder);
        self.within.iter().all(has) && !self.without.iter().any(has)
    }

    /// Offer the entries named `name`, best ranked first. `cost` is the whole cost for one in a
    /// folder, at least `least`, if it fits there.
    fn offer_all(
        &self,
        best: &mut Best,
        name: usize,
        least: u32,
        cost: impl Fn(u32) -> Option<u32>,
    ) {
        for entry in self.base.entries_of(name) {
            let rank = self.rank(entry);
            if rank.saturating_add(least) >= best.bar() {
                return;
            }
            let place = self.base.place[entry];
            if !self.index.is_gone(entry)
                && self.admits(place)
                && let Some(cost) = cost(self.inside(place))
            {
                best.offer(cost + rank, entry as EntryId);
            }
        }
    }

    #[inline]
    fn rank(&self, entry: usize) -> u32 {
        (self.base.rank.get(entry)).map_or(u32::MAX, |&rank| u32::from(rank))
    }

    /// Whether no name from `name` on can get in at a cost of `least` or more.
    #[inline]
    fn is_done(&self, best: &Best, name: usize, least: u32) -> bool {
        let first = self.base.entries_at.get(name).copied().unwrap_or(0);
        self.rank(first as usize).saturating_add(least) >= best.bar()
    }

    /// The names that could have all of `words` at `anchor`.
    fn blocks(&self, words: &[&Word], anchor: Anchor) -> Blocks<'a> {
        let mut runs = Vec::new();
        for word in words {
            if word.glob {
                let pieces = word.text.split(|&byte| is_wild(byte));
                pieces.for_each(|piece| grams::wanted(piece, Anchor::Anywhere, &mut runs));
            } else {
                grams::wanted(&word.text, anchor, &mut runs);
            }
        }
        if let [extension] = &self.query.extensions[..] {
            let ending = [b".", &extension[..]].concat();
            grams::wanted(&ending, Anchor::Anywhere, &mut runs);
        }
        match runs.is_empty() {
            true => Blocks::All(0..self.base.names().div_ceil(BLOCK) as u32),
            false => Blocks::Having(self.base.grams.having(&mut runs)),
        }
    }

    /// The names of a block.
    fn block(&self, block: u32) -> Range<usize> {
        let first = block as usize * BLOCK;
        first..(first + BLOCK).min(self.base.names())
    }

    /// Call `each` with the names of a block that have `word`.
    fn having(&self, block: u32, word: &Word, mut each: impl FnMut(usize)) {
        let names = self.block(block);
        if word.glob {
            return names.for_each(each);
        }
        let base = self.base;
        let at = |name: usize| base.text_at.get(name).map_or(0, |&at| at as usize);
        let end = at(names.end);
        let mut name = names.start;
        let mut from = at(name);
        while let Some(found) = (base.text.get(from..end)).and_then(|text| word.finder.find(text)) {
            while name < names.end && at(name + 1) <= from + found {
                name += 1;
            }
            each(name);
            name += 1;
            from = at(name);
        }
    }

    /// Go through `blocks` with `each`, spread over the cores: for the passes that may have to read
    /// a good part of the names. A stretch at a time, so it still stops when nothing further on can
    /// get in at a cost of `least`.
    fn spread(
        &self,
        best: &mut Best,
        mut blocks: Blocks,
        least: u32,
        each: impl Fn(&mut Best, u32) + Sync,
    ) {
        /// Reading fewer than this takes less time than waking another core.
        const PART: usize = 128;
        // Little at first: the best names are at the front, and often enough of them.
        let mut size = PART;
        loop {
            let stretch: Vec<u32> = blocks.by_ref().take(size).collect();
            let Some(&first) = stretch.first() else {
                return;
            };
            if self.is_done(best, self.block(first).start, least) {
                return;
            }
            let each = |best: &mut Best, blocks: &[u32]| {
                for &block in blocks {
                    if self.is_done(best, self.block(block).start, least) {
                        return;
                    }
                    each(best, block);
                    best.tell();
                }
            };
            if stretch.len() <= PART {
                each(best, &stretch);
            } else {
                let shared = &*best;
                let parts: Vec<Best> = (stretch.par_chunks(PART.max(stretch.len() / 32)))
                    .map(|blocks| {
                        let mut best = shared.apart();
                        each(&mut best, blocks);
                        best
                    })
                    .collect();
                parts.into_iter().for_each(|part| best.take_in(part));
            }
            size *= 16;
        }
    }

    /// What was added to the disk since the index was built, at the cost `of` gives it.
    fn added(&self, best: &mut Best, of: fn(&Self, &Added) -> Option<u32>) {
        for (at, added) in self.index.added.iter().enumerate() {
            let rank = u32::from(added.rank);
            if self.index.is_there(added)
                && rank < best.bar()
                && self.admits(added.place)
                && let Some(cost) = of(self, added)
                && self.query.admits(&added.folded.text)
            {
                best.offer(cost + rank, (self.base.entries() + at) as EntryId);
            }
        }
    }

    fn exactly(&self, added: &Added) -> Option<u32> {
        let folded = &added.folded;
        let fit = self.fit(u64::MAX, &folded.text, |at| {
            folded.starts.contains(&(at as u32))
        });
        self.total(&fit, self.inside(added.place))
    }
}
