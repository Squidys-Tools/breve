//! Which folders have a word of the query in their path. Folders are numbered so that everything
//! under one follows it, so a matching folder marks a run of bits.

use std::ops::Range;

use crate::base::Base;
use crate::builder::FOLDER;
use crate::index::Index;
use crate::query::Word;
use crate::score;
use crate::tree::NO_PARENT;

/// A word shorter than this in a path says nothing: nearly every path has it.
const SHORTEST: usize = 2;

#[derive(Clone)]
pub struct Cover {
    built: Vec<u64>,
    /// The folders added since the index was built.
    added: Vec<bool>,
    /// How many entries are in the marked folders.
    pub entries: usize,
}

impl Cover {
    /// The folders whose path has `word` where a word starts.
    pub fn new(index: &Index, base: &Base, word: &Word) -> Cover {
        let mut cover = Cover {
            built: vec![0; base.folders().div_ceil(64)],
            added: Vec::new(),
            entries: 0,
        };
        if word.text.len() < SHORTEST {
            cover.added = vec![false; index.added_folders.len()];
            return cover;
        }
        cover.search(base, word);
        for folder in &index.added_folders {
            let entry = &index.added[folder.entry as usize];
            let starts = |at: usize| entry.folded.starts.contains(&(at as u32));
            let marked = cover.has(base, folder.parent)
                || is_named(score::cost(word, &entry.folded.text, starts));
            cover.added.push(marked);
        }
        cover
    }

    fn search(&mut self, base: &Base, word: &Word) {
        let ends = base.folder_text_at.get(1..).unwrap_or(&[]);
        if word.glob {
            (0..ends.len()).for_each(|name| self.consider(base, word, name));
            return;
        }
        let mut from = 0;
        let mut name = 0;
        while let Some(found) =
            (base.folder_text.get(from..)).and_then(|text| word.finder.find(text))
        {
            let at = from + found;
            // The name it is in, mostly a few on from the last.
            let mut step = 1;
            while ends.get(name + step).is_some_and(|&end| end as usize <= at) {
                name += step;
                step *= 2;
            }
            let near = ends
                .get(name..(name + step + 1).min(ends.len()))
                .unwrap_or(&[]);
            name += near.partition_point(|&end| end as usize <= at);
            let Some(&end) = ends.get(name) else {
                return;
            };
            self.consider(base, word, name);
            from = end as usize;
            name += 1;
        }
    }

    /// Mark the folders of folder name `name` if it has the word where one of its own starts.
    fn consider(&mut self, base: &Base, word: &Word, name: usize) {
        let Some(&[start, end]) = base.folder_text_at.get(name..name + 2) else {
            return;
        };
        let end = (end as usize).saturating_sub(1);
        let text = base.folder_text.get(start as usize..end).unwrap_or(&[]);
        let named = base.named(name);
        // Where a word starts inside a run of letters is only kept with the whole names.
        let whole = std::cell::OnceCell::new();
        let starts = |at: usize| {
            let Some(&byte) = text.get(at) else {
                return false;
            };
            let after_other = at == 0 || !text[at - 1].is_ascii_alphanumeric();
            if byte.is_ascii_alphanumeric() && after_other && text.is_ascii() {
                return true;
            }
            let whole = whole.get_or_init(|| {
                (named.first())
                    .and_then(|&folder| base.folder_name.get(folder as usize))
                    .map_or(0, |&name| base.text_span(name as usize).start)
            });
            base.starts_word(whole + at)
        };
        if is_named(score::cost(word, text, starts)) {
            for &folder in named {
                self.mark(base, base.under(folder));
            }
        }
    }

    fn mark(&mut self, base: &Base, folders: Range<u32>) {
        let (start, end) = (folders.start as usize, folders.end as usize);
        // Already under a marked folder.
        if start >= end || self.built[start / 64] >> (start % 64) & 1 == 1 {
            return;
        }
        // Folders under this one marked before it are counted twice, which only guides a choice.
        self.entries += base.children_count(folders);
        let (first, last) = (start / 64, (end - 1) / 64);
        let head = u64::MAX << (start % 64);
        let tail = u64::MAX >> (63 - (end - 1) % 64);
        if first == last {
            self.built[first] |= head & tail;
        } else {
            self.built[first] |= head;
            self.built[first + 1..last].fill(u64::MAX);
            self.built[last] |= tail;
        }
    }

    /// Keep the folders that are in `other` too.
    pub fn keep(&mut self, base: &Base, other: &Cover) {
        (self.built.iter_mut().zip(&other.built)).for_each(|(bits, other)| *bits &= other);
        (self.added.iter_mut().zip(&other.added)).for_each(|(marked, other)| *marked &= other);
        let count = |folder| base.children(folder).len();
        self.entries = self.folders().map(count).sum();
    }

    #[inline]
    pub fn has(&self, base: &Base, folder: u32) -> bool {
        if folder == NO_PARENT {
            return false;
        }
        debug_assert_eq!(folder & FOLDER, 0);
        let at = folder as usize;
        match at.checked_sub(base.folders()) {
            None => self.built[at / 64] >> (at % 64) & 1 == 1,
            Some(added) => self.added.get(added).copied().unwrap_or(false),
        }
    }

    /// The marked folders of the built index.
    pub fn folders(&self) -> impl Iterator<Item = u32> + '_ {
        self.built.iter().enumerate().flat_map(|(at, &bits)| {
            let mut bits = bits;
            std::iter::from_fn(move || {
                if bits == 0 {
                    return None;
                }
                let bit = bits.trailing_zeros();
                bits &= bits - 1;
                Some(at as u32 * 64 + bit)
            })
        })
    }
}

/// A folder in the path counts when the word starts one of its own words.
fn is_named(cost: Option<u32>) -> bool {
    cost.is_some_and(|cost| cost < score::INSIDE)
}
