//! Making an index from what was read of the disk.

use std::hash::Hasher;
use std::io::{self, Seek, Write};

use hashbrown::{HashTable, hash_table};
use rayon::prelude::*;

use crate::fold::{self, Folded};
use crate::grams::Collector;
use crate::layout::{Column, Writer};
use crate::rank;
use crate::tree::{NO_PARENT, Name, Tree, TreeFile, TreeFolder};

/// In `Column::Place`: the entry is this folder itself, not a file in it.
pub const FOLDER: u32 = 1 << 31;

/// Names are folded on every core, this many before they are put in the index in order.
const FOLDED_AT_ONCE: usize = 1 << 16;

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

/// The error for more files than an index can number: 4 GB of names, some 200 million files.
pub fn too_many() -> io::Error {
    io::Error::new(io::ErrorKind::FileTooLarge, "too many files to index")
}

/// The different names of a tree, each once.
struct Names {
    /// Where each is in the tree's text.
    of: Vec<Name>,
    /// Of the folders, in the index's order.
    folders: Vec<u32>,
    entries: Vec<Entry>,
}

/// Number the names, and turn the files into entries of them, which are not ranked yet.
fn names(text: &[u8], folders: &[TreeFolder], files: Vec<TreeFile>, order: &Order) -> Names {
    let mut ids: HashTable<u32> = HashTable::new();
    let mut of: Vec<Name> = Vec::new();
    let hash = |name: Name| {
        let mut hasher = NameHasher::default();
        hasher.write(name.of(text));
        hasher.finish()
    };
    let mut intern = |name: Name| {
        let same = |&id: &u32| of[id as usize].of(text) == name.of(text);
        let id = match ids.entry(hash(name), same, |&id| hash(of[id as usize])) {
            hash_table::Entry::Occupied(known) => return *known.get(),
            hash_table::Entry::Vacant(new) => *new.insert(of.len() as u32).get(),
        };
        of.push(name);
        id
    };
    let folder_names: Vec<u32> = (order.folder.iter())
        .map(|&folder| intern(folders[folder as usize].name))
        .collect();
    // An entry is as large as a file, so they take the files' own memory.
    let mut entries: Vec<Entry> = (files.into_iter())
        .map(|file| Entry {
            name: intern(file.name),
            place: order.number[file.folder as usize],
            rank: 0,
            modified: file.modified,
        })
        .collect();
    for (at, &name) in folder_names.iter().enumerate() {
        if folders[order.folder[at] as usize].parent != NO_PARENT {
            entries.push(Entry {
                name,
                place: at as u32 | FOLDER,
                rank: 0,
                modified: 0,
            });
        }
    }
    Names {
        of,
        folders: folder_names,
        entries,
    }
}

/// Rank the entries by their age at `now`. `above` has each folder's parent.
fn rank(text: &[u8], names: &mut Names, above: &[u32], now: u32) {
    // What each folder's place adds to the rank of what is in it.
    let mut places = vec![0u32; above.len()];
    let mut folded = Folded::default();
    for (at, &parent) in above.iter().enumerate() {
        if parent != NO_PARENT {
            folded.refill(names.of[names.folders[at] as usize].of(text));
            places[at] = places[parent as usize] + rank::folder(&folded.text);
        }
    }
    let of_name: Vec<u16> = (names.of.par_iter())
        .map_init(Folded::default, |folded, name| {
            folded.refill(name.of(text));
            rank::name(&folded.text)
        })
        .collect();
    names.entries.par_iter_mut().for_each(|entry| {
        let (place, age) = match entry.place & FOLDER {
            0 => (entry.place, now.saturating_sub(entry.modified)),
            // A folder's own date says when something was last put in it, which a build does all
            // day: no better than a month old.
            _ => (above[(entry.place & !FOLDER) as usize], 30 * 24 * 60 * 60),
        };
        entry.rank = rank::entry(of_name[entry.name as usize], places[place as usize], age);
    });
}

/// Number the names again, best ranked first, and sort the entries by them. The names' new order.
fn reorder(text: &[u8], names: &mut Names) -> Vec<u32> {
    // A root's name has no entry, and goes last.
    let mut best = vec![u16::MAX; names.of.len()];
    for entry in &names.entries {
        let best = &mut best[entry.name as usize];
        *best = entry.rank.min(*best);
    }
    let mut by_rank: Vec<u32> = (0..names.of.len() as u32).collect();
    by_rank
        .par_sort_unstable_by_key(|&name| (best[name as usize], names.of[name as usize].of(text)));
    drop(best);
    let mut renumbered = vec![0u32; by_rank.len()];
    for (to, &from) in by_rank.iter().enumerate() {
        renumbered[from as usize] = to as u32;
    }
    for entry in &mut names.entries {
        entry.name = renumbered[entry.name as usize];
    }
    for name in &mut names.folders {
        *name = renumbered[*name as usize];
    }
    (names.entries).par_sort_unstable_by_key(|entry| (entry.name, entry.rank, entry.place));
    by_rank
}

/// Write the index of `tree` to `out`, ranking files by their age at `now` (seconds since 1970).
/// `note` is kept beside it. Each part of the tree is let go once it is used: with millions of
/// files that halves what this needs.
pub fn write<W: Write + Seek>(tree: Tree, now: u32, note: &[u8], out: W) -> io::Result<()> {
    if tree.len() >= FOLDER as usize || tree.text.len() > u32::MAX as usize {
        return Err(too_many());
    }
    let order = order(&tree);
    let folders = order.folder.len();
    let above: Vec<u32> = (order.folder.iter())
        .map(|&folder| match tree.folders[folder as usize].parent {
            NO_PARENT => NO_PARENT,
            parent => order.number[parent as usize],
        })
        .collect();

    let mut names = names(&tree.text, &tree.folders, tree.files, &order);
    rank(&tree.text, &mut names, &above, now);
    let by_rank = reorder(&tree.text, &mut names);

    // The folders' names again by themselves, to find the folders a path's words name.
    let mut named: Vec<u32> = names.folders.clone();
    named.sort_unstable();
    named.dedup();
    let mut folder_text = Text::default();
    let mut folder_names = named.iter().copied().peekable();

    // The names are most of the index, so they go to the file a batch at a time.
    let mut writer = Writer::new(out)?;
    let text_start = writer.begin()?;
    let mut text = Vec::new();
    let mut text_length = 0;
    let mut text_at = Vec::with_capacity(by_rank.len() + 1);
    let mut word_starts = Vec::new();
    let mut letters = Vec::with_capacity(by_rank.len());
    let mut collector = Collector::default();
    let mut folded = vec![Folded::default(); FOLDED_AT_ONCE.min(by_rank.len())];
    for some in by_rank.chunks(FOLDED_AT_ONCE) {
        (folded.par_iter_mut().zip(some)).for_each(|(folded, &name)| {
            folded.refill(names.of[name as usize].of(&tree.text));
        });
        for folded in &folded[..some.len()] {
            word_starts.resize((text_length + folded.text.len() + 1).div_ceil(64), 0u64);
            for &start in &folded.starts {
                let at = text_length + start as usize;
                word_starts[at / 64] |= 1 << (at % 64);
            }
            if folder_names.next_if_eq(&(text_at.len() as u32)).is_some() {
                folder_text.push(&folded.text);
            }
            text_at.push(text_length as u32);
            text.extend_from_slice(&folded.text);
            text.push(0);
            text_length += folded.text.len() + 1;
            letters.push(fold::summary(folded));
            collector.add(folded);
        }
        writer.extend(&text)?;
        text.clear();
    }
    text_at.push(text_length as u32);
    drop(folded);
    let folder_text = folder_text.finish();
    let collected = collector.finish();
    if text_length > u32::MAX as usize || !collected.is_whole() {
        return Err(too_many());
    }
    writer.end(Column::Text, text_start);
    writer.column(Column::TextAt, &text_at)?;
    drop(text_at);
    writer.column(Column::Starts, &word_starts)?;
    drop(word_starts);
    writer.column(Column::Letters, &letters)?;
    drop(letters);
    let original_start = writer.begin()?;
    let mut original_length = 0;
    let mut original_at = Vec::with_capacity(by_rank.len() + 1);
    for some in by_rank.chunks(FOLDED_AT_ONCE) {
        for &name in some {
            let name = names.of[name as usize].of(&tree.text);
            original_at.push(original_length);
            original_length += name.len() as u32;
            text.extend_from_slice(name);
        }
        writer.extend(&text)?;
        text.clear();
    }
    original_at.push(original_length);
    writer.end(Column::Original, original_start);
    writer.column(Column::OriginalAt, &original_at)?;
    let count = by_rank.len();
    drop((original_at, text, by_rank, names.of, tree.text));
    let (entries, folder_names) = (names.entries, names.folders);

    let of: Vec<u32> = (folder_names.iter())
        .map(|name| named.partition_point(|other| other < name) as u32)
        .collect();
    let (named_at, named) = grouped(&of, named.len());

    let mut counts = vec![0u32; count];
    for entry in &entries {
        counts[entry.name as usize] += 1;
    }
    let entries_at = starts(counts.into_iter());

    let folder = |at: usize| &tree.folders[order.folder[at] as usize];
    let column = |of: &dyn Fn(usize) -> u64| (0..folders).map(of).collect::<Vec<u64>>();

    writer.column(Column::EntriesAt, &entries_at)?;
    drop(entries_at);
    writer.column(Column::Place, &each(&entries, |entry| entry.place))?;
    writer.column(Column::Rank, &each(&entries, |entry| entry.rank))?;
    writer.column(Column::Modified, &each(&entries, |entry| entry.modified))?;
    let inside = each(&entries, |entry| match entry.place & FOLDER {
        0 => entry.place,
        _ => above[(entry.place & !FOLDER) as usize],
    });
    drop(entries);
    let (children_at, children) = grouped(&inside, folders);
    drop(inside);
    writer.column(Column::FolderParent, &above)?;
    writer.column(Column::FolderName, &folder_names)?;
    writer.column(Column::FolderEnd, &order.end)?;
    writer.column(Column::FolderStamp, &column(&|at| folder(at).stamp as u64))?;
    writer.column(Column::FolderNumber, &column(&|at| folder(at).number))?;
    writer.column(Column::ChildrenAt, &children_at)?;
    writer.column(Column::Children, &children)?;
    writer.column(Column::FolderText, &folder_text.text)?;
    writer.column(Column::FolderTextAt, &folder_text.at)?;
    writer.column(Column::NamedAt, &named_at)?;
    writer.column(Column::Named, &named)?;
    writer.column(Column::Grams, &collected.runs)?;
    writer.column(Column::GramAt, &collected.at)?;
    writer.column(Column::Postings, &collected.postings)?;
    writer.finish(note)
}

fn each<T>(entries: &[Entry], of: impl Fn(&Entry) -> T) -> Vec<T> {
    entries.iter().map(of).collect()
}
