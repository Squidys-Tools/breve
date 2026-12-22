//! Which names could contain a query's text, without reading them. Names are taken in blocks of
//! [`BLOCK`]; every run of one to three bytes a block's names contain leads to the block. Blocks are
//! in the names' order, best ranked first, so a search reads them in that order and stops as soon as
//! nothing further on can beat what it has.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use crate::fold::Folded;

pub const BLOCK: usize = 32;
/// Before a run at the start of a name, and at the start of a word. Folding leaves neither in a name.
const NAME: u8 = 2;
const WORD: u8 = 1;
/// Marks a run's postings as one bit for each block, rather than a list of them.
const DENSE: u32 = 1 << 31;

fn key(run: &[u8]) -> u32 {
    run.iter().fold(0, |key, &byte| key << 8 | u32::from(byte))
}

/// Where in the names a query's text must be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    NameStart,
    WordStart,
    Anywhere,
}

/// The runs a name must contain to have `text` at `anchor`.
pub fn wanted(text: &[u8], anchor: Anchor, runs: &mut Vec<u32>) {
    let marker = match anchor {
        Anchor::NameStart => Some(NAME),
        Anchor::WordStart => Some(WORD),
        Anchor::Anywhere => None,
    };
    if let (Some(marker), [first, rest @ ..]) = (marker, text) {
        runs.push(match rest {
            [] => key(&[marker, *first]),
            [second, ..] => key(&[marker, *first, *second]),
        });
    }
    match text.len() {
        0 => {}
        1 | 2 => runs.push(key(text)),
        _ => runs.extend(text.windows(3).map(key)),
    }
}

/// Every run in a name, with repeats.
fn contained(name: &Folded, runs: &mut Vec<u32>) {
    let text = &name.text;
    let mut pair = 0;
    for (at, &byte) in text.iter().enumerate() {
        let run = pair << 8 | u32::from(byte);
        runs.push(u32::from(byte));
        if at >= 1 {
            runs.push(run & 0xffff);
        }
        if at >= 2 {
            runs.push(run & 0xff_ffff);
        }
        pair = run & 0xffff;
    }
    let mut mark = |marker: u8, at: usize| {
        if let Some(&first) = text.get(at) {
            runs.push(key(&[marker, first]));
            if let Some(&second) = text.get(at + 1) {
                runs.push(key(&[marker, first, second]));
            }
        }
    };
    mark(NAME, 0);
    for &start in &name.starts {
        mark(WORD, start as usize);
    }
}

/// Spreads a run's three bytes over the hash: they are small and alike.
#[derive(Default)]
struct RunHasher(u64);

impl Hasher for RunHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u32(u32::from(byte));
        }
    }
    fn write_u32(&mut self, value: u32) {
        self.0 = (self.0 ^ u64::from(value))
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .rotate_left(26);
    }
}

#[derive(Default)]
struct List {
    /// One more than the last block added.
    next: u32,
    count: u32,
    /// The distance from each block to the one before, seven bits to a byte.
    gaps: Vec<u8>,
}

/// Collects the runs of names given in order.
#[derive(Default)]
pub struct Collector {
    lists: HashMap<u32, List, BuildHasherDefault<RunHasher>>,
    runs: Vec<u32>,
    names: usize,
}

/// The columns [`Collector`] makes.
#[derive(Default)]
pub struct Collected {
    pub runs: Vec<u32>,
    pub at: Vec<u32>,
    pub postings: Vec<u8>,
}

impl Collected {
    /// Whether every run's place could be told, which takes less than 2 GB of them.
    pub fn is_whole(&self) -> bool {
        self.postings.len() < DENSE as usize
    }
}

impl Collector {
    pub fn add(&mut self, name: &Folded) {
        contained(name, &mut self.runs);
        self.names += 1;
        if self.names.is_multiple_of(BLOCK) {
            self.flush();
        }
    }

    fn flush(&mut self) {
        let block = (self.names.div_ceil(BLOCK) - 1) as u32;
        self.runs.sort_unstable();
        self.runs.dedup();
        for run in self.runs.drain(..) {
            let list = self.lists.entry(run).or_default();
            let mut gap = block - list.next;
            while gap >= 0x80 {
                list.gaps.push(gap as u8 | 0x80);
                gap >>= 7;
            }
            list.gaps.push(gap as u8);
            list.next = block + 1;
            list.count += 1;
        }
    }

    pub fn finish(mut self) -> Collected {
        if !self.runs.is_empty() {
            self.flush();
        }
        let bitmap = self.names.div_ceil(BLOCK).div_ceil(8);
        let mut lists: Vec<(u32, List)> = self.lists.into_iter().collect();
        lists.sort_unstable_by_key(|(run, _)| *run);
        let mut collected = Collected::default();
        for (run, list) in lists {
            let dense = list.gaps.len() > bitmap;
            collected.runs.push(run);
            collected
                .at
                .push(collected.postings.len() as u32 | if dense { DENSE } else { 0 });
            if dense {
                let start = collected.postings.len();
                collected.postings.resize(start + bitmap, 0);
                for block in Blocks::list(&list.gaps) {
                    collected.postings[start + block as usize / 8] |= 1 << (block % 8);
                }
            } else {
                collected.postings.extend_from_slice(&list.gaps);
            }
        }
        collected.at.push(collected.postings.len() as u32);
        collected
    }
}

/// The blocks having one run, in order.
#[derive(Clone)]
pub enum Blocks<'a> {
    List { gaps: &'a [u8], next: u32 },
    Bits { bits: &'a [u8], next: u32 },
}

impl<'a> Blocks<'a> {
    fn list(gaps: &'a [u8]) -> Blocks<'a> {
        Blocks::List { gaps, next: 0 }
    }

    /// How much there is to read: short lists are read first.
    fn size(&self) -> usize {
        match self {
            Blocks::List { gaps, .. } => gaps.len(),
            Blocks::Bits { bits, .. } => 8 * bits.len(),
        }
    }

    /// Take the first block at `from` or after it.
    fn next_from(&mut self, from: u32) -> Option<u32> {
        match self {
            Blocks::List { .. } => self.find(|&block| block >= from),
            Blocks::Bits { next, .. } => {
                *next = from.max(*next);
                self.next()
            }
        }
    }

    /// The first block at `from` or after it, left to be found again.
    fn peek_from(&mut self, from: u32) -> Option<u32> {
        if let Blocks::Bits { next, .. } = self {
            *next = from.max(*next);
            return self.clone().next();
        }
        loop {
            let mut ahead = self.clone();
            let block = ahead.next()?;
            if block >= from {
                return Some(block);
            }
            *self = ahead;
        }
    }
}

impl Iterator for Blocks<'_> {
    type Item = u32;

    #[inline]
    fn next(&mut self) -> Option<u32> {
        match self {
            Blocks::List { gaps, next } => {
                let mut gap = 0;
                let mut shift = 0;
                loop {
                    let (&byte, rest) = gaps.split_first()?;
                    *gaps = rest;
                    gap |= u32::from(byte & 0x7f) << shift;
                    if byte < 0x80 {
                        break;
                    }
                    shift = (shift + 7).min(28);
                }
                let block = next.checked_add(gap)?;
                *next = block.checked_add(1)?;
                Some(block)
            }
            Blocks::Bits { bits, next } => {
                let mut at = *next as usize / 8;
                let mut byte = *bits.get(at)? & (0xff << (*next % 8));
                while byte == 0 {
                    at += 1;
                    byte = *bits.get(at)?;
                }
                let block = at as u32 * 8 + byte.trailing_zeros();
                *next = block + 1;
                Some(block)
            }
        }
    }
}

/// The run columns of an open index.
#[derive(Clone, Copy)]
pub struct Grams<'a> {
    pub runs: &'a [u32],
    pub at: &'a [u32],
    pub postings: &'a [u8],
}

impl<'a> Grams<'a> {
    /// The blocks having `run`; None when no name has it.
    fn blocks(&self, run: u32) -> Option<Blocks<'a>> {
        let place = self.runs.binary_search(&run).ok()?;
        let (start, end) = (*self.at.get(place)?, *self.at.get(place + 1)?);
        let bytes = (self.postings).get((start & !DENSE) as usize..(end & !DENSE) as usize)?;
        Some(if start & DENSE == 0 {
            Blocks::list(bytes)
        } else {
            Blocks::Bits {
                bits: bytes,
                next: 0,
            }
        })
    }

    /// All the blocks having every one of `runs`, at once: quicker than [`Grams::having`] for a
    /// search that will look at them all.
    pub fn set(&self, runs: &[u32], names: usize) -> BlockSet {
        let none = BlockSet::none(names);
        let mut set = BlockSet(vec![u64::MAX; none.0.len()]);
        for &run in runs {
            match self.blocks(run) {
                None => return none,
                Some(Blocks::Bits { bits, .. }) => {
                    let (words, last) = bits.as_chunks::<8>();
                    let mut all = words.iter().map(|word| u64::from_le_bytes(*word)).chain(
                        (!last.is_empty()).then(|| {
                            last.iter()
                                .rev()
                                .fold(0, |bits, &byte| bits << 8 | u64::from(byte))
                        }),
                    );
                    (set.0.iter_mut()).for_each(|bits| *bits &= all.next().unwrap_or(0));
                }
                Some(list) => {
                    let mut listed = none.clone();
                    for block in list {
                        if let Some(bits) = listed.0.get_mut(block as usize / 64) {
                            *bits |= 1 << (block % 64);
                        }
                    }
                    set = set.and(&listed);
                }
            }
        }
        set
    }

    /// The blocks having every one of `runs`, in order.
    pub fn having(&self, runs: &mut Vec<u32>) -> Intersection<'a> {
        runs.sort_unstable();
        runs.dedup();
        let mut all = Vec::with_capacity(runs.len());
        for &run in runs.iter() {
            match self.blocks(run) {
                Some(blocks) => all.push(blocks),
                None => return Intersection { all: Vec::new() },
            }
        }
        all.sort_by_key(Blocks::size);
        // The rarest few leave little for the rest to rule out; reading them costs more.
        all.truncate(5);
        Intersection { all }
    }
}

/// Some of the blocks, a bit for each.
#[derive(Clone)]
pub struct BlockSet(Vec<u64>);

impl BlockSet {
    pub fn none(names: usize) -> BlockSet {
        BlockSet(vec![0; names.div_ceil(BLOCK).div_ceil(64)])
    }

    #[inline]
    pub fn has(&self, block: u32) -> bool {
        let bits = self.0.get(block as usize / 64);
        bits.is_some_and(|bits| bits >> (block % 64) & 1 == 1)
    }

    pub fn and(mut self, other: &BlockSet) -> BlockSet {
        (self.0.iter_mut().zip(&other.0)).for_each(|(bits, other)| *bits &= other);
        self
    }

    pub fn or(mut self, other: &BlockSet) -> BlockSet {
        (self.0.iter_mut().zip(&other.0)).for_each(|(bits, other)| *bits |= other);
        self
    }

    pub fn and_not(mut self, other: &BlockSet) -> BlockSet {
        (self.0.iter_mut().zip(&other.0)).for_each(|(bits, other)| *bits &= !other);
        self
    }
}

impl IntoIterator for BlockSet {
    type Item = u32;
    type IntoIter = InSet;

    fn into_iter(self) -> InSet {
        InSet {
            bits: self.0.first().copied().unwrap_or(0),
            at: 0,
            set: self,
        }
    }
}

pub struct InSet {
    set: BlockSet,
    at: usize,
    /// Those of the word at `at` still to come.
    bits: u64,
}

impl Iterator for InSet {
    type Item = u32;

    #[inline]
    fn next(&mut self) -> Option<u32> {
        while self.bits == 0 {
            self.at += 1;
            self.bits = *self.set.0.get(self.at)?;
        }
        let block = self.at as u32 * 64 + self.bits.trailing_zeros();
        self.bits &= self.bits - 1;
        Some(block)
    }
}

/// Blocks that are in all of the lists, in order; none for no lists.
pub struct Intersection<'a> {
    all: Vec<Blocks<'a>>,
}

impl Iterator for Intersection<'_> {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        let (first, others) = self.all.split_first_mut()?;
        let mut block = first.next()?;
        'candidate: loop {
            for other in others.iter_mut() {
                let at = other.peek_from(block)?;
                if at > block {
                    block = first.next_from(at)?;
                    continue 'candidate;
                }
            }
            return Some(block);
        }
    }
}
