//! The passes over the names that have the query's words as they were typed.

use rayon::prelude::*;

use super::Search;
use super::best::Best;
use crate::cover::Cover;
use crate::grams::Anchor;
use crate::index::EntryId;
use crate::query::Word;
use crate::score;

/// Folders with this few entries are read through rather than searched for among all names.
const FEW: usize = 4_000;

/// Which fits a pass takes: each name is taken by one pass only.
struct Pass {
    anchor: Anchor,
    from: u32,
    to: u32,
}

/// How several words, not all in the name, are looked for.
enum Way {
    /// The word with this place is the first that is in the name.
    FirstInName(usize),
    /// In these folders, whose paths have the words with a bit here.
    InFolders(Cover, u32),
}

const PASSES: [Pass; 3] = [
    Pass {
        anchor: Anchor::NameStart,
        from: score::EXACT,
        to: score::WORD_START,
    },
    Pass {
        anchor: Anchor::WordStart,
        from: score::WORD_START,
        to: score::INSIDE,
    },
    Pass {
        anchor: Anchor::Anywhere,
        from: score::INSIDE,
        to: u32::MAX,
    },
];

impl Search<'_> {
    pub(super) fn passes(&self, best: &mut Best) {
        if let Some(folders) = self.few_folders() {
            self.in_folders(best, folders, 0);
        } else if let [word] = self.words[..] {
            self.one_word(best, word);
        } else {
            self.no_words(best);
        }
    }

    /// Several words. The ways they can fit are looked at together, one to a core: each takes long
    /// enough, and the best of any is soon what the others must beat. The search is given back
    /// knowing the folders that have each word in their path.
    pub(super) fn several_words(self, best: &mut Best) -> Self {
        let (mut in_name, mut in_path) = (best.apart(), best.apart());
        let ((), covered) = rayon::join(
            || {
                if self.few_folders().is_none() {
                    self.all_in_name(&mut in_name);
                }
            },
            || {
                let search = self.covered();
                search.added(&mut in_path, Self::exactly);
                match search.few_folders() {
                    Some(folders) => search.in_folders(&mut in_path, folders, 0),
                    None => search.some_in_path(&mut in_path),
                }
                search
            },
        );
        best.take_in(in_name);
        best.take_in(in_path);
        covered
    }

    /// The folders asked for (`in:`), if so few that they are quickest read through.
    fn few_folders(&self) -> Option<&Cover> {
        let fewest = self.within.iter().min_by_key(|cover| cover.entries);
        fewest.filter(|cover| cover.entries <= FEW)
    }

    fn one_word(&self, best: &mut Best, word: &Word) {
        if word.glob {
            let any = Pass {
                anchor: Anchor::Anywhere,
                from: score::WORD_START,
                to: u32::MAX,
            };
            return self.pass(best, word, any);
        }
        for mut pass in PASSES {
            // Typed with its punctuation, `.pdf`, it starts where no word does.
            if pass.anchor == Anchor::WordStart && !word.text[0].is_ascii_alphanumeric() {
                pass.anchor = Anchor::Anywhere;
            }
            self.pass(best, word, pass);
        }
    }

    fn pass(&self, best: &mut Best, word: &Word, pass: Pass) {
        let base = self.base;
        for block in self.blocks(&[word], pass.anchor) {
            if self.is_done(best, self.block(block).start, pass.from) {
                return;
            }
            self.having(block, word, |name| {
                let span = base.text_span(name);
                let text = self.text(name);
                let cost = score::cost(word, text, |at| base.starts_word(span.start + at));
                if let Some(cost) = cost
                    && (pass.from..pass.to).contains(&cost)
                    && self.query.admits(text)
                {
                    self.offer_all(best, name, cost, |_| Some(cost));
                }
            });
        }
    }

    /// Only filters.
    fn no_words(&self, best: &mut Best) {
        for block in self.blocks(&[], Anchor::Anywhere) {
            for name in self.block(block) {
                if self.is_done(best, name, 0) {
                    return;
                }
                if self.query.admits(self.text(name)) {
                    self.offer_all(best, name, 0, |_| Some(0));
                }
            }
        }
    }

    /// Several words, all in the name.
    fn all_in_name(&self, best: &mut Best) {
        // The longest is in the fewest names.
        let Some(rarest) = self.words.iter().max_by_key(|word| word.text.len()) else {
            return;
        };
        let blocks = self.blocks(&self.words, Anchor::Anywhere);
        self.spread(best, blocks, 0, |best, block| {
            self.having(block, rarest, |name| {
                let fit = self.fit_name(name);
                if fit.missing == 0 && self.query.admits(self.text(name)) {
                    let cost = fit.sum / self.words.len() as u32;
                    self.offer_all(best, name, cost, |_| Some(cost));
                }
            });
        });
    }

    /// Several words, some in the name and the others in the path.
    fn some_in_path(&self, best: &mut Best) {
        let mut above: Option<Cover> = None;
        let mut ways = Vec::new();
        for (at, cover) in self.covers.iter().enumerate() {
            if at > 0 || self.covers[1..].iter().any(|cover| cover.entries > 0) {
                ways.push(Way::FirstInName(at));
            }
            // From here on the words up to this one are all in the path.
            let mut both = cover.clone();
            if let Some(above) = &above {
                both.keep(&self.base, above);
            }
            if both.entries <= FEW {
                ways.push(Way::InFolders(both, u32::MAX >> (31 - at)));
                break;
            }
            above = Some(both);
        }
        let parts: Vec<Best> = (ways.par_iter())
            .map(|way| {
                let mut best = best.apart();
                match way {
                    Way::FirstInName(at) => self.first_in_name(&mut best, *at),
                    Way::InFolders(folders, missing) => {
                        self.in_folders(&mut best, folders, *missing);
                    }
                }
                best
            })
            .collect();
        parts.into_iter().for_each(|part| best.take_in(part));
    }

    /// Several words, the one at `at` the first of those in the name, and others in the path.
    fn first_in_name(&self, best: &mut Best, at: usize) {
        let word = self.words[at];
        let count = self.words.len() as u32;
        // The words before it are in the path, or else one after it is.
        let least = (at as u32).max(1) * score::IN_PATH / count;
        let blocks = self.blocks(&[word], Anchor::Anywhere);
        self.spread(best, blocks, least, |best, block| {
            self.having(block, word, |name| {
                if self.is_done(best, name, least) || !self.is_covered(name, at) {
                    return;
                }
                let fit = self.fit_name(name);
                let least = (fit.sum + fit.missing.count_ones() * score::IN_PATH) / count;
                if fit.missing != 0
                    && fit.missing.trailing_ones() == at as u32
                    && !self.is_done(best, name, least)
                    && self.query.admits(self.text(name))
                {
                    self.offer_all(best, name, least, |folder| self.total(&fit, folder));
                }
            });
        });
    }

    /// Whether some entry named `name` has the words in its path that it must with the one at `at`
    /// the first in its name, as far as a look at a few of them tells: those before it, or for the
    /// first word any other. Much quicker than looking for those words in the name.
    fn is_covered(&self, name: usize, at: usize) -> bool {
        const LOOK: usize = 8;
        let entries = self.base.entries_of(name);
        entries.len() > LOOK
            || (self.base.place.get(entries).unwrap_or(&[]).iter()).any(|&place| {
                let folder = self.inside(place);
                let has = |cover: &Cover| cover.has(&self.base, folder);
                match at {
                    0 => self.covers[1..].iter().any(has),
                    _ => self.covers[..at].iter().all(has),
                }
            })
    }

    /// Everything in these folders whose name lacks the words `missing` has a bit for.
    fn in_folders(&self, best: &mut Best, folders: &Cover, missing: u32) {
        const PART: usize = 32;
        let folders: Vec<u32> = folders.folders().collect();
        let shared = &*best;
        let read = |folders: &[u32]| {
            let mut best = shared.apart();
            for &folder in folders {
                for &entry in self.base.children(folder) {
                    self.in_folder(&mut best, folder, entry as usize, missing);
                }
                best.tell();
            }
            best
        };
        let parts: Vec<Best> = match folders.len() {
            0..=PART => vec![read(&folders)],
            _ => folders.par_chunks(PART).map(read).collect(),
        };
        parts.into_iter().for_each(|part| best.take_in(part));
    }

    fn in_folder(&self, best: &mut Best, folder: u32, entry: usize, missing: u32) {
        let rank = self.rank(entry);
        let place = self.base.place.get(entry).copied().unwrap_or(0);
        if rank >= best.bar() || self.index.is_gone(entry) || !self.admits(place) {
            return;
        }
        let name = self.base.name_of(entry);
        let fit = self.fit_name(name);
        if fit.missing & missing == missing
            && let Some(cost) = self.total(&fit, folder)
            && self.query.admits(self.text(name))
        {
            best.offer(cost + rank, entry as EntryId);
        }
    }
}
