//! The pass for when little is found as typed: names spelt nearly like it, and names that have its
//! letters in turn with others between them.

use super::Search;
use super::best::{Best, Blocks};
use crate::fold;
use crate::grams::{self, Anchor, BlockSet};
use crate::index::{Added, EntryId};
use crate::query::Word;
use crate::score;

/// The most to find so: past the first few it is guesswork.
const LOOSE: usize = 20;

impl Search<'_> {
    pub(super) fn loosely(&self, added: &Added) -> Option<u32> {
        match self.exactly(added) {
            Some(_) => None,
            None => self.loose_cost(&added.folded.text, &added.folded.starts),
        }
    }

    /// The names that every word is in, some only loosely. The first letter of each word is taken
    /// to be right.
    pub(super) fn loose_names(&self, best: &mut Best) {
        if self.words.iter().any(|word| word.glob) {
            return;
        }
        let count = self.words.len() as u32;
        let least = score::INITIALS / count;
        let mut found = best.fewer(LOOSE);
        // What is there already, by its path, isn't put there again.
        let mut there = best.entries();
        let mut runs = Vec::new();
        for word in &self.words {
            grams::wanted(&word.text[..1], Anchor::WordStart, &mut runs);
            for number in word.numbers() {
                grams::wanted(number, Anchor::Anywhere, &mut runs);
            }
        }
        let blocks = self.base.grams.set(&runs, self.base.names());
        // The few blocks that could have a word with one typo come first: with enough of those
        // found, little is left to look at.
        let one = Nearly::new(self, &blocks, 1);
        self.spread(&mut found, one.blocks(), least, |best, block| {
            self.loose_block(best, &there, block, |at| one.words[at].has(block));
        });
        let others = Blocks::Set(blocks.clone().and_not(&one.any).into_iter());
        self.spread(&mut found, others, least, |best, block| {
            self.loose_block(best, &there, block, |_| false);
        });
        let least = (score::INSIDE + 2 * score::TYPO) / count;
        let most = self
            .words
            .iter()
            .map(|word| score::typos(word.text.len()))
            .max();
        if most >= Some(2) && least < found.bar() {
            let two = Nearly::new(self, &blocks, 2);
            there.extend(found.entries());
            self.spread(&mut found, two.blocks(), least, |best, block| {
                let near = |at: usize| two.words[at].has(block) || one.words[at].has(block);
                self.loose_block(best, &there, block, near);
            });
        }
        best.take_in(found);
    }

    /// The names of a block that have every word, with typos only in those that are `near`.
    fn loose_block(
        &self,
        best: &mut Best,
        there: &[EntryId],
        block: u32,
        near: impl Fn(usize) -> bool,
    ) {
        let names = self.block(block);
        let first = names.start;
        let letters = self.base.letters.get(names).unwrap_or(&[]);
        let mut could = u32::MAX;
        for (at, word) in self.words.iter().enumerate() {
            let typos = if near(at) {
                score::typos(word.text.len())
            } else {
                0
            };
            could &= could_have(word, typos, letters);
            if could == 0 {
                return;
            }
        }
        while could != 0 {
            let name = first + could.trailing_zeros() as usize;
            could &= could - 1;
            let text = self.text(name);
            let is_possible = |(at, word): (usize, &&Word)| near(at) || has_in_turn(word, text);
            if !self.words.iter().enumerate().all(is_possible) {
                continue;
            }
            let mut starts = std::mem::take(&mut best.scratch);
            self.base.word_starts(name, &mut starts);
            let cost = self.loose_cost(text, &starts);
            best.scratch = starts;
            let entries = self.base.entries_of(name);
            if let Some(cost) = cost
                && self.query.admits(text)
                && !there
                    .iter()
                    .any(|&entry| entries.contains(&(entry as usize)))
            {
                self.offer_all(best, name, cost, |_| Some(cost));
            }
        }
    }

    /// The cost of a name that every word is in, some only loosely.
    fn loose_cost(&self, text: &[u8], starts: &[u32]) -> Option<u32> {
        let mut sum = 0;
        let mut loose = false;
        for word in &self.words {
            let exact = score::cost(word, text, |at| starts.contains(&(at as u32)));
            sum += match exact {
                Some(cost) => cost,
                None => {
                    loose = true;
                    score::loose_cost(word, text, starts)?
                }
            };
        }
        loose.then(|| sum / self.words.len() as u32)
    }
}

/// The blocks that could have words with typos.
struct Nearly {
    words: Vec<BlockSet>,
    any: BlockSet,
}

impl Nearly {
    /// Those of `blocks` that could have each word with this many typos, if it may have as many.
    /// Cut into one part more than that, it has some part without any. A letter is left out
    /// between the parts, for two swapped across the cut.
    fn new(search: &Search, blocks: &BlockSet, typos: u32) -> Nearly {
        let names = search.base.names();
        let parts = typos as usize + 1;
        let nearly = |word: &&Word| {
            let mut near = BlockSet::none(names);
            if score::typos(word.text.len()) < typos {
                return near;
            }
            let length = word.text.len() / parts;
            for part in 0..parts {
                let mut runs = Vec::new();
                if part == 0 {
                    grams::wanted(&word.text[..length], Anchor::WordStart, &mut runs);
                } else {
                    let last = part + 1 == parts;
                    let end = if last {
                        word.text.len()
                    } else {
                        (part + 1) * length
                    };
                    let rest = &word.text[part * length + 1..end];
                    grams::wanted(rest, Anchor::Anywhere, &mut runs);
                }
                near = near.or(&search.base.grams.set(&runs, names));
            }
            near.and(blocks)
        };
        let words: Vec<BlockSet> = search.words.iter().map(nearly).collect();
        let any = (words.iter()).fold(BlockSet::none(names), |any, word| any.or(word));
        Nearly { words, any }
    }

    fn blocks(&self) -> Blocks<'static> {
        Blocks::Set(self.any.clone().into_iter())
    }
}

/// Which names of a block, by their `letters` (`fold::summary`), could have `word` with so many
/// typos: a bit for each. A letter a name lacks is one at least, and the first is never one.
fn could_have(word: &Word, typos: u32, letters: &[u64]) -> u32 {
    let first = word.text.first().map_or(0, |&byte| fold::initial(byte));
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") {
        // SAFETY: the processor has it.
        return unsafe { could_have_avx2(word.letters, first, typos, letters) };
    }
    could_have_all(word.letters, first, typos, letters)
}

/// Four names at a time.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn could_have_avx2(wanted: u64, first: u64, typos: u32, letters: &[u64]) -> u32 {
    could_have_all(wanted, first, typos, letters)
}

#[inline(always)]
fn could_have_all(wanted: u64, first: u64, typos: u32, letters: &[u64]) -> u32 {
    let test = |allow: fn(u64) -> u64| {
        let mut could = 0;
        for (at, letters) in letters.iter().enumerate() {
            let lacks = allow(wanted & !letters) | first & !letters;
            could |= u32::from(lacks == 0) << at;
        }
        could
    };
    // Each takes one letter off those lacking.
    let one = |lacks: u64| lacks & lacks.wrapping_sub(1);
    match typos {
        0 => test(|lacks| lacks),
        1 => test(one),
        _ => test(|lacks| {
            let lacks = lacks & lacks.wrapping_sub(1);
            lacks & lacks.wrapping_sub(1)
        }),
    }
}

/// Whether the name could have `word` as typed, as initials or with letters skipped: it has the
/// letters in turn, wherever they are.
#[inline]
fn has_in_turn(word: &Word, text: &[u8]) -> bool {
    let mut wanted = word.text.iter();
    let mut next = wanted.next();
    for byte in text {
        if next == Some(byte) {
            next = wanted.next();
        }
    }
    next.is_none()
}
