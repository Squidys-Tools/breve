//! The best entries a search found so far, and the blocks of names it goes through.

use std::collections::BinaryHeap;
use std::ops::Range;

use crate::grams::{InSet, Intersection};
use crate::index::EntryId;

pub(super) struct Best {
    limit: usize,
    /// What an entry must cost less than, whatever is here.
    ceiling: u32,
    /// The worst on top, to be replaced.
    heap: BinaryHeap<(u32, EntryId)>,
    /// Memory for a pass to use again with each name.
    pub scratch: Vec<u32>,
}

impl Best {
    pub fn new(limit: usize) -> Best {
        Best {
            limit,
            ceiling: u32::MAX,
            heap: BinaryHeap::with_capacity(limit + 1),
            scratch: Vec::new(),
        }
    }

    /// For a part of the search done apart, to be taken in by this.
    pub fn apart(&self) -> Best {
        Best {
            ceiling: self.bar(),
            ..Best::new(self.limit)
        }
    }

    /// For a pass that shouldn't add more than `limit`.
    pub fn fewer(&self, limit: usize) -> Best {
        Best {
            limit: limit.min(self.limit),
            ..self.apart()
        }
    }

    pub fn take_in(&mut self, part: Best) {
        for (cost, entry) in part.heap {
            self.offer(cost, entry);
        }
    }

    /// The cost an entry must beat to get in.
    #[inline]
    pub fn bar(&self) -> u32 {
        match self.heap.peek() {
            Some(&(cost, _)) if self.heap.len() >= self.limit => cost.min(self.ceiling),
            _ => self.ceiling,
        }
    }

    pub fn offer(&mut self, cost: u32, entry: EntryId) {
        if cost >= self.bar() {
            return;
        }
        if self.heap.len() >= self.limit {
            self.heap.pop();
        }
        self.heap.push((cost, entry));
    }

    pub fn len(&self) -> usize {
        self.heap.len()
    }

    pub fn entries(&self) -> Vec<EntryId> {
        self.heap.iter().map(|&(_, entry)| entry).collect()
    }

    /// Each entry with its cost, best first.
    pub fn into_sorted(self) -> Vec<(u32, EntryId)> {
        self.heap.into_sorted_vec()
    }
}

/// Blocks of names to look at, best ranked first.
pub(super) enum Blocks<'a> {
    All(Range<u32>),
    Having(Intersection<'a>),
    Set(InSet),
}

impl Iterator for Blocks<'_> {
    type Item = u32;

    #[inline]
    fn next(&mut self) -> Option<u32> {
        match self {
            Blocks::All(range) => range.next(),
            Blocks::Having(blocks) => blocks.next(),
            Blocks::Set(blocks) => blocks.next(),
        }
    }
}
