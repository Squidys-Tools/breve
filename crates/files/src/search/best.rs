//! The best entries a search found so far, and the blocks of names it goes through.

use std::collections::BinaryHeap;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::grams::{InSet, Intersection};
use crate::index::EntryId;

pub(super) struct Best {
    limit: usize,
    /// What an entry must cost less than, whatever is here: shared with the other parts of the
    /// search, which run at the same time.
    ceiling: Arc<AtomicU32>,
    /// The worst on top, to be replaced.
    heap: BinaryHeap<(u32, EntryId)>,
    /// Memory for a pass to use again with each name.
    pub scratch: Vec<u32>,
}

impl Best {
    pub fn new(limit: usize) -> Best {
        Best {
            limit,
            ceiling: Arc::new(AtomicU32::new(u32::MAX)),
            heap: BinaryHeap::with_capacity(limit + 1),
            scratch: Vec::new(),
        }
    }

    /// For a part of the search done apart, to be taken in by this.
    pub fn apart(&self) -> Best {
        Best {
            ceiling: self.ceiling.clone(),
            ..Best::new(self.limit)
        }
    }

    /// For a pass that shouldn't add more than `limit`.
    pub fn fewer(&self, limit: usize) -> Best {
        Best {
            ceiling: Arc::new(AtomicU32::new(self.bar())),
            ..Best::new(limit.min(self.limit))
        }
    }

    /// Tell the other parts what they must beat, or do as well as: which of those that cost the
    /// same get in mustn't depend on which part was quicker.
    pub fn tell(&self) {
        if let Some(&(cost, _)) = self.heap.peek()
            && self.heap.len() >= self.limit
        {
            let ceiling = cost.saturating_add(1);
            self.ceiling.fetch_min(ceiling, Ordering::Relaxed);
        }
    }

    pub fn take_in(&mut self, part: Best) {
        for found in part.heap {
            self.heap.push(found);
            if self.heap.len() > self.limit {
                self.heap.pop();
            }
        }
        self.tell();
    }

    /// The cost an entry must beat to get in.
    #[inline]
    pub fn bar(&self) -> u32 {
        let ceiling = self.ceiling.load(Ordering::Relaxed);
        match self.heap.peek() {
            Some(&(cost, _)) if self.heap.len() >= self.limit => cost.min(ceiling),
            _ => ceiling,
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
