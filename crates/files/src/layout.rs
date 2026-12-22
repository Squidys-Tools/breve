//! The index's file: a header, then columns of plain little numbers and text, each read in place from
//! the mapped file. Nothing is parsed when it opens, and a column no search touches is never read
//! from the disk. A damaged file can give wrong names but not a crash: every read is bounds checked.

use std::io;
use std::ops::Range;

/// Changes when a column does: a file of another version is thrown away and built again.
const VERSION: u32 = 2;
const MAGIC: [u8; 8] = *b"brvfiles";
const HEADER: usize = 16 + COLUMNS * 16;
const COLUMNS: usize = 24;

/// The columns, in the order the file has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    /// Each different name once, folded, a zero byte after each. Best ranked name first.
    Text,
    /// Where each name starts in `Text`, and one more for the end.
    TextAt,
    /// One bit for each byte of `Text`: a word starts there.
    Starts,
    /// Each name's letters (`fold::summary`).
    Letters,
    /// The names as they are on disk.
    Original,
    OriginalAt,
    /// Each name's first entry, and one more for the end. A name's entries are best ranked first.
    EntriesAt,
    /// Each entry's folder: the one it is in, or for a folder itself, marked with `FOLDER`.
    Place,
    Rank,
    Modified,
    /// Folders are numbered so that all of a folder's subfolders follow it, up to its `FolderEnd`.
    FolderParent,
    FolderName,
    FolderEnd,
    FolderStamp,
    FolderNumber,
    /// Each folder's first child in `Children`, and one more for the end.
    ChildrenAt,
    /// The entries in each folder.
    Children,
    /// Each different folder name once, as `Text`, for matching the words of a path.
    FolderText,
    FolderTextAt,
    /// The folders of each of those names.
    NamedAt,
    Named,
    /// Runs of one to three bytes that names contain, sorted, and the blocks of names having each.
    Grams,
    GramAt,
    Postings,
}

/// The file's bytes: mapped, or for a new index in memory until it is saved.
pub enum Bytes {
    Mapped(memmap2::Mmap),
    /// As u64s, so every column is aligned.
    Owned(Vec<u64>),
}

impl Bytes {
    pub fn as_slice(&self) -> &[u8] {
        match self {
            Bytes::Mapped(map) => map,
            Bytes::Owned(words) => bytemuck::cast_slice(words),
        }
    }
}

pub struct File {
    bytes: Bytes,
    columns: [Range<usize>; COLUMNS],
    note: Range<usize>,
}

fn damaged(what: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("the file index is damaged: {what}"),
    )
}

fn number(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

impl File {
    pub fn open(bytes: Bytes) -> io::Result<File> {
        let slice = bytes.as_slice();
        if slice.get(..8) != Some(&MAGIC[..]) {
            return Err(damaged("not an index"));
        }
        if number(slice, 8) != Some(u64::from(VERSION)) {
            return Err(damaged("another version"));
        }
        let mut columns = [const { 0..0 }; COLUMNS];
        let mut end = HEADER;
        for (at, column) in columns.iter_mut().enumerate() {
            *column = range(slice, 16 + at * 16).ok_or_else(|| damaged("a column is cut off"))?;
            end = column.end;
        }
        let note = end.next_multiple_of(8);
        let length = number(slice, note).ok_or_else(|| damaged("no note"))? as usize;
        let note = note + 8..(note + 8).saturating_add(length);
        if note.end > slice.len() {
            return Err(damaged("the note is cut off"));
        }
        Ok(File {
            bytes,
            columns,
            note,
        })
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.bytes.as_slice()
    }

    /// What whoever built the index wrote beside it.
    pub fn note(&self) -> &[u8] {
        &self.bytes.as_slice()[self.note.clone()]
    }

    pub fn bytes(&self, column: Column) -> &[u8] {
        &self.bytes.as_slice()[self.columns[column as usize].clone()]
    }

    /// A column of numbers. Empty if the file has it at an impossible place.
    pub fn numbers<T: bytemuck::AnyBitPattern>(&self, column: Column) -> &[T] {
        bytemuck::try_cast_slice(self.bytes(column)).unwrap_or(&[])
    }
}

fn range(slice: &[u8], at: usize) -> Option<Range<usize>> {
    let start = number(slice, at)? as usize;
    let end = start.checked_add(number(slice, at + 8)? as usize)?;
    (end <= slice.len()).then_some(start..end)
}

/// Writes the columns, in order.
pub struct Writer {
    bytes: Vec<u64>,
    /// Bytes used of the last word.
    length: usize,
    written: usize,
}

impl Writer {
    pub fn new(capacity: usize) -> Writer {
        let mut writer = Writer {
            bytes: Vec::with_capacity(capacity.div_ceil(8) + HEADER),
            length: HEADER,
            written: 0,
        };
        writer.bytes.resize(HEADER.div_ceil(8), 0);
        writer.header(0, u64::from_le_bytes(MAGIC));
        writer.header(8, u64::from(VERSION));
        writer
    }

    fn header(&mut self, at: usize, value: u64) {
        self.bytes[at / 8] = value.to_le();
    }

    fn append(&mut self, data: &[u8]) -> usize {
        let start = self.length.next_multiple_of(8);
        self.length = start + data.len();
        self.bytes.resize(self.length.div_ceil(8), 0);
        bytemuck::cast_slice_mut(&mut self.bytes)[start..start + data.len()].copy_from_slice(data);
        start
    }

    pub fn column<T: bytemuck::NoUninit>(&mut self, column: Column, data: &[T]) {
        assert_eq!(
            column as usize, self.written,
            "columns are written in order"
        );
        self.written += 1;
        let data: &[u8] = bytemuck::cast_slice(data);
        let start = self.append(data);
        self.header(16 + column as usize * 16, start as u64);
        self.header(24 + column as usize * 16, data.len() as u64);
    }

    pub fn finish(mut self, note: &[u8]) -> Bytes {
        assert_eq!(self.written, COLUMNS, "every column is written");
        self.append(&(note.len() as u64).to_le_bytes());
        self.append(note);
        Bytes::Owned(self.bytes)
    }
}
