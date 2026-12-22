//! Making an index from what was read of the disk.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use rayon::prelude::*;

use crate::fold::{self, Folded};
use crate::grams::Collector;
use crate::layout::{Bytes, Column, Writer};
use crate::rank;
use crate::tree::{NO_PARENT, Tree};

/// In `Column::Place`: the entry is this folder itself, not a file in it.
pub const FOLDER: u32 = 1 << 31;

#[derive(Clone, Copy)]
struct Entry {
    name: u32,
    place: u32,
    rank: u16,
    modified: u32,
}

/// Names are hashed a word at a time; there are millions.
#[derive(Default)]
struct NameHasher(u64);

impl Hasher for NameHasher {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 29)
    }
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.write_u64(u64::from_le_bytes(word));
        }
    }
    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }
}

/// A tree's folders in the index's order: each followed by everything under it.
struct Order {
    /// The index's number for each of the tree's folders.
    number: Vec<u32>,
    /// The tree's folder for each of the index's.
    folder: Vec<u32>,
    end: Vec<u32>,
}

fn order(tree: &Tree) -> Order {
    let count = tree.folders.len();
    // How many folders each one has under it and itself. A parent is always before its children.
    let mut size = vec![1u32; count];
    for (at, folder) in tree.folders.iter().enumerate().rev() {
        if folder.parent != NO_PARENT {
            size[folder.parent as usize] += size[at];
        }
    }
    let mut number = vec![0; count];
    let mut next = vec![0; count];
    let mut root = 0;
    for (at, folder) in tree.folders.iter().enumerate() {
        let slot = match folder.parent {
            NO_PARENT => &mut root,
            parent => &mut next[parent as usize],
        };
        number[at] = *slot;
        *slot += size[at];
        next[at] = number[at] + 1;
    }
    let mut folder = vec![0; count];
    let mut end = vec![0; count];
    for (at, &to) in number.iter().enumerate() {
        folder[to as usize] = at as u32;
        end[to as usize] = to + size[at];
    }
    Order {
        number,
        folder,
        end,
    }
}

/// Counts to starts: where each group begins, and one more for the end.
fn starts(counts: impl Iterator<Item = u32>) -> Vec<u32> {
    let mut at = 0;
    let mut starts: Vec<u32> = counts
        .map(|count| {
            let start = at;
            at += count;
            start
        })
        .collect();
    starts.push(at);
    starts
}

/// Group `0..of.len()` by the number `of` gives each: the starts of the `groups` and the members.
fn grouped(of: &[u32], groups: usize) -> (Vec<u32>, Vec<u32>) {
    let mut counts = vec![0u32; groups];
    for &group in of {
        counts[group as usize] += 1;
    }
    let starts = starts(counts.into_iter());
    let mut next = starts.clone();
    let mut members = vec![0; of.len()];
    for (member, &group) in of.iter().enumerate() {
        let slot = &mut next[group as usize];
        members[*slot as usize] = member as u32;
        *slot += 1;
    }
    (starts, members)
}

/// The names as they are folded, one after another with a zero byte after each.
#[derive(Default)]
struct Text {
    text: Vec<u8>,
    at: Vec<u32>,
}

impl Text {
    fn push(&mut self, name: &[u8]) {
        self.at.push(self.text.len() as u32);
        self.text.extend_from_slice(name);
        self.text.push(0);
    }

    fn finish(mut self) -> Text {
        self.at.push(self.text.len() as u32);
        self
    }
}

/// Build the index of `tree`, ranking files by their age at `now` (seconds since 1970). `note` is
/// kept beside it.
pub fn build(tree: &Tree, now: u32, note: &[u8]) -> Bytes {
    let order = order(tree);
    let folders = order.folder.len();

    let mut ids: HashMap<&[u8], u32, BuildHasherDefault<NameHasher>> = HashMap::default();
    let mut names: Vec<&[u8]> = Vec::new();
    let mut intern = |name| {
        let name = tree.text(name);
        *ids.entry(name).or_insert_with(|| {
            names.push(name);
            names.len() as u32 - 1
        })
    };
    let folder_names: Vec<u32> = (order.folder.iter())
        .map(|&folder| intern(tree.folders[folder as usize].name))
        .collect();
    let file_names: Vec<u32> = tree.files.iter().map(|file| intern(file.name)).collect();
    drop(ids);

    let folded: Vec<Folded> = names.par_iter().map(|name| Folded::new(name)).collect();

    // What each folder's place adds to the rank of what is in it.
    let mut places = vec![0u32; folders];
    for at in 0..folders {
        let parent = tree.folders[order.folder[at] as usize].parent;
        if parent != NO_PARENT {
            let above = places[order.number[parent as usize] as usize];
            places[at] = above + rank::folder(&folded[folder_names[at] as usize].text);
        }
    }

    let mut entries: Vec<Entry> = Vec::with_capacity(tree.len());
    for (at, &name) in folder_names.iter().enumerate() {
        let folder = &tree.folders[order.folder[at] as usize];
        if folder.parent != NO_PARENT {
            let above = places[order.number[folder.parent as usize] as usize];
            entries.push(Entry {
                name,
                place: at as u32 | FOLDER,
                // A folder's own date says when something was last put in it, which a build does
                // all day: no better than a month old.
                rank: rank::entry(&folded[name as usize].text, above, 30 * 24 * 60 * 60),
                modified: 0,
            });
        }
    }
    entries.par_extend(tree.files.par_iter().zip(&file_names).map(|(file, &name)| {
        let place = order.number[file.folder as usize];
        Entry {
            name,
            place,
            rank: rank::entry(
                &folded[name as usize].text,
                places[place as usize],
                now.saturating_sub(file.modified),
            ),
            modified: file.modified,
        }
    }));

    // Number the names again, best ranked first. A root's name has no entry, and goes last.
    let mut best = vec![u16::MAX; names.len()];
    for entry in &entries {
        let best = &mut best[entry.name as usize];
        *best = entry.rank.min(*best);
    }
    let mut by_rank: Vec<u32> = (0..names.len() as u32).collect();
    by_rank.par_sort_unstable_by_key(|&name| (best[name as usize], names[name as usize]));
    let mut renumbered = vec![0u32; names.len()];
    for (to, &from) in by_rank.iter().enumerate() {
        renumbered[from as usize] = to as u32;
    }
    for entry in &mut entries {
        entry.name = renumbered[entry.name as usize];
    }
    entries.par_sort_unstable_by_key(|entry| (entry.name, entry.rank, entry.place));

    let mut text = Text::default();
    let mut original = Vec::with_capacity(tree.text.len() / 2);
    let mut original_at = Vec::with_capacity(names.len() + 1);
    let mut word_starts = Vec::new();
    let mut letters = Vec::with_capacity(names.len());
    let mut collector = Collector::default();
    for &name in &by_rank {
        let folded = &folded[name as usize];
        let base = text.text.len();
        word_starts.resize((base + folded.text.len() + 1).div_ceil(64), 0u64);
        for &start in &folded.starts {
            let at = base + start as usize;
            word_starts[at / 64] |= 1 << (at % 64);
        }
        text.push(&folded.text);
        letters.push(fold::summary(folded));
        original_at.push(original.len() as u32);
        original.extend_from_slice(names[name as usize]);
        collector.add(folded);
    }
    original_at.push(original.len() as u32);
    let text = text.finish();
    let collected = collector.finish();

    let mut counts = vec![0u32; names.len()];
    for entry in &entries {
        counts[entry.name as usize] += 1;
    }
    let entries_at = starts(counts.into_iter());

    let above: Vec<u32> = (order.folder.iter())
        .map(|&folder| match tree.folders[folder as usize].parent {
            NO_PARENT => NO_PARENT,
            parent => order.number[parent as usize],
        })
        .collect();
    let inside: Vec<u32> = (entries.iter())
        .map(|entry| match entry.place & FOLDER {
            0 => entry.place,
            _ => above[(entry.place & !FOLDER) as usize],
        })
        .collect();
    let (children_at, children) = grouped(&inside, folders);

    // The folders' names again by themselves, to find the folders a path's words name.
    let folder_names: Vec<u32> = (folder_names.iter())
        .map(|&name| renumbered[name as usize])
        .collect();
    let mut named: Vec<u32> = folder_names.clone();
    named.sort_unstable();
    named.dedup();
    let mut folder_text = Text::default();
    for &name in &named {
        folder_text.push(&folded[by_rank[name as usize] as usize].text);
    }
    let folder_text = folder_text.finish();
    let of: Vec<u32> = (folder_names.iter())
        .map(|name| named.partition_point(|other| other < name) as u32)
        .collect();
    let (named_at, named) = grouped(&of, named.len());

    let folder = |at: usize| &tree.folders[order.folder[at] as usize];
    let column = |of: &dyn Fn(usize) -> u64| (0..folders).map(of).collect::<Vec<u64>>();

    let mut writer = Writer::new(64 * tree.len());
    writer.column(Column::Text, &text.text);
    writer.column(Column::TextAt, &text.at);
    writer.column(Column::Starts, &word_starts);
    writer.column(Column::Letters, &letters);
    writer.column(Column::Original, &original);
    writer.column(Column::OriginalAt, &original_at);
    writer.column(Column::EntriesAt, &entries_at);
    writer.column(Column::Place, &each(&entries, |entry| entry.place));
    writer.column(Column::Rank, &each(&entries, |entry| entry.rank));
    writer.column(Column::Modified, &each(&entries, |entry| entry.modified));
    writer.column(Column::FolderParent, &above);
    writer.column(Column::FolderName, &folder_names);
    writer.column(Column::FolderEnd, &order.end);
    writer.column(Column::FolderStamp, &column(&|at| folder(at).stamp as u64));
    writer.column(Column::FolderNumber, &column(&|at| folder(at).number));
    writer.column(Column::ChildrenAt, &children_at);
    writer.column(Column::Children, &children);
    writer.column(Column::FolderText, &folder_text.text);
    writer.column(Column::FolderTextAt, &folder_text.at);
    writer.column(Column::NamedAt, &named_at);
    writer.column(Column::Named, &named);
    writer.column(Column::Grams, &collected.runs);
    writer.column(Column::GramAt, &collected.at);
    writer.column(Column::Postings, &collected.postings);
    writer.finish(note)
}

fn each<T>(entries: &[Entry], of: impl Fn(&Entry) -> T) -> Vec<T> {
    entries.iter().map(of).collect()
}
