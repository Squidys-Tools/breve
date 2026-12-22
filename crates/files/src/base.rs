//! An index as it was built: read only, in place.

use std::ops::Range;

use crate::grams::Grams;
use crate::layout::{Column, File};

/// The columns of an open index, as slices. Cheap to make; one is made for each search.
#[derive(Clone, Copy)]
pub struct Base<'a> {
    pub text: &'a [u8],
    pub text_at: &'a [u32],
    pub starts: &'a [u64],
    pub letters: &'a [u64],
    original: &'a [u8],
    original_at: &'a [u32],
    pub entries_at: &'a [u32],
    pub place: &'a [u32],
    pub rank: &'a [u16],
    pub modified: &'a [u32],
    pub folder_parent: &'a [u32],
    pub folder_name: &'a [u32],
    pub folder_end: &'a [u32],
    pub folder_stamp: &'a [i64],
    pub folder_number: &'a [u64],
    children_at: &'a [u32],
    children: &'a [u32],
    pub folder_text: &'a [u8],
    pub folder_text_at: &'a [u32],
    named_at: &'a [u32],
    named: &'a [u32],
    pub grams: Grams<'a>,
}

/// `at[group]..at[group + 1]`, or nothing where a damaged file has no such range.
fn span(at: &[u32], group: usize) -> Range<usize> {
    match at.get(group..group + 2) {
        Some(&[start, end]) if start <= end => start as usize..end as usize,
        _ => 0..0,
    }
}

impl<'a> Base<'a> {
    pub fn new(file: &'a File) -> Base<'a> {
        Base {
            text: file.bytes(Column::Text),
            text_at: file.numbers(Column::TextAt),
            starts: file.numbers(Column::Starts),
            letters: file.numbers(Column::Letters),
            original: file.bytes(Column::Original),
            original_at: file.numbers(Column::OriginalAt),
            entries_at: file.numbers(Column::EntriesAt),
            place: file.numbers(Column::Place),
            rank: file.numbers(Column::Rank),
            modified: file.numbers(Column::Modified),
            folder_parent: file.numbers(Column::FolderParent),
            folder_name: file.numbers(Column::FolderName),
            folder_end: file.numbers(Column::FolderEnd),
            folder_stamp: file.numbers(Column::FolderStamp),
            folder_number: file.numbers(Column::FolderNumber),
            children_at: file.numbers(Column::ChildrenAt),
            children: file.numbers(Column::Children),
            folder_text: file.bytes(Column::FolderText),
            folder_text_at: file.numbers(Column::FolderTextAt),
            named_at: file.numbers(Column::NamedAt),
            named: file.numbers(Column::Named),
            grams: Grams {
                runs: file.numbers(Column::Grams),
                at: file.numbers(Column::GramAt),
                postings: file.bytes(Column::Postings),
            },
        }
    }

    pub fn names(&self) -> usize {
        self.letters.len()
    }

    pub fn entries(&self) -> usize {
        self.place.len()
    }

    pub fn folders(&self) -> usize {
        self.folder_parent.len()
    }

    /// Name `name` as it is on disk.
    pub fn original(&self, name: usize) -> &'a [u8] {
        self.original
            .get(span(self.original_at, name))
            .unwrap_or(&[])
    }

    /// Where name `name` is in `text`, without the zero byte after it.
    pub fn text_span(&self, name: usize) -> Range<usize> {
        let span = span(self.text_at, name);
        let end = span.end.min(self.text.len());
        span.start.min(end)..end.saturating_sub(1).max(span.start.min(end))
    }

    pub fn starts_word(&self, at: usize) -> bool {
        (self.starts.get(at / 64)).is_some_and(|bits| bits >> (at % 64) & 1 == 1)
    }

    /// The places in name `name` where a word starts, into `starts`.
    pub fn word_starts(&self, name: usize, starts: &mut Vec<u32>) {
        starts.clear();
        let span = self.text_span(name);
        let mut at = span.start;
        while at < span.end {
            let bits = self.starts.get(at / 64).copied().unwrap_or(0) >> (at % 64);
            if bits == 0 {
                at = (at / 64 + 1) * 64;
                continue;
            }
            at += bits.trailing_zeros() as usize;
            if at < span.end {
                starts.push((at - span.start) as u32);
            }
            at += 1;
        }
    }

    pub fn entries_of(&self, name: usize) -> Range<usize> {
        let span = span(self.entries_at, name);
        span.start..span.end.min(self.place.len())
    }

    pub fn name_of(&self, entry: usize) -> usize {
        (self
            .entries_at
            .partition_point(|&start| start as usize <= entry))
        .saturating_sub(1)
    }

    /// The entries in folder `folder`.
    pub fn children(&self, folder: u32) -> &'a [u32] {
        self.children
            .get(span(self.children_at, folder as usize))
            .unwrap_or(&[])
    }

    /// How many entries are in the folders `folders`, themselves in a row.
    pub fn children_count(&self, folders: Range<u32>) -> usize {
        let at = |folder: u32| self.children_at.get(folder as usize).copied().unwrap_or(0);
        at(folders.end).saturating_sub(at(folders.start)) as usize
    }

    /// The folders whose name is number `name` of the folder names.
    pub fn named(&self, name: usize) -> &'a [u32] {
        self.named.get(span(self.named_at, name)).unwrap_or(&[])
    }

    /// The folder and everything under it.
    pub fn under(&self, folder: u32) -> Range<u32> {
        let end = self.folder_end.get(folder as usize).copied().unwrap_or(0);
        folder..end.min(self.folders() as u32)
    }
}
