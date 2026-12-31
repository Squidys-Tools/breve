//! The index a search runs on: the file as it was built, and what changed on the disk since. The
//! changes are kept apart, a few thousand at most; past that the whole index is built again.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::base::Base;
use crate::builder::{self, FOLDER};
use crate::fold::Folded;
use crate::layout::{Bytes, Column, File};
use crate::os;
use crate::rank;
use crate::tree::{NO_PARENT, Tree};

/// Changes past this many slow each search more than building the index again is worth.
const MOST_CHANGES: usize = 8_000;

/// A file or folder of an [`Index`], good until the index changes.
pub type EntryId = u32;

/// An entry found since the index was built.
#[derive(Clone)]
pub(crate) struct Added {
    pub name: Arc<[u8]>,
    pub folded: Folded,
    /// As `Column::Place`, counting the added folders on from the built ones.
    pub place: u32,
    pub rank: u16,
    pub modified: u32,
    pub gone: bool,
}

#[derive(Clone)]
pub(crate) struct AddedFolder {
    pub parent: u32,
    /// Its place in `added`.
    pub entry: u32,
    pub stamp: i64,
    pub number: u64,
}

#[derive(Clone)]
pub struct Index {
    file: Arc<File>,
    /// How many entries and folders the file has.
    entries: usize,
    folders: usize,
    /// One bit for each entry and folder of the file that is gone from the disk.
    gone: Vec<u64>,
    gone_folders: Vec<u64>,
    gone_count: usize,
    pub(crate) added: Vec<Added>,
    pub(crate) added_folders: Vec<AddedFolder>,
    /// New stamps of folders of the file.
    stamps: HashMap<u32, i64>,
}

fn bit(bits: &[u64], at: usize) -> bool {
    bits.get(at / 64)
        .is_some_and(|word| word >> (at % 64) & 1 == 1)
}

impl Index {
    pub fn new(file: File) -> Index {
        let base = Base::new(&file);
        Index {
            entries: base.entries(),
            folders: base.folders(),
            gone: vec![0; base.entries().div_ceil(64)],
            gone_folders: vec![0; base.folders().div_ceil(64)],
            gone_count: 0,
            added: Vec::new(),
            added_folders: Vec::new(),
            stamps: HashMap::new(),
            file: Arc::new(file),
        }
    }

    /// The index of `tree`, in memory; see [`builder::write`].
    pub fn build(tree: Tree, now: u32, note: &[u8]) -> std::io::Result<Index> {
        let mut bytes = Cursor::new(Vec::new());
        builder::write(tree, now, note, &mut bytes)?;
        Index::open(Bytes::owned(bytes.get_ref()))
    }

    pub fn open(bytes: Bytes) -> std::io::Result<Index> {
        Ok(Index::new(File::open(bytes)?))
    }

    pub fn file(&self) -> &File {
        &self.file
    }

    pub(crate) fn base(&self) -> Base<'_> {
        Base::new(&self.file)
    }

    /// How many files and folders it has.
    pub fn len(&self) -> usize {
        let added = self.added.iter().filter(|added| self.is_there(added));
        let added = added.count();
        self.entries - self.gone_count + added
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub(crate) fn is_gone(&self, entry: usize) -> bool {
        self.gone_count != 0 && bit(&self.gone, entry)
    }

    /// Whether an added entry can be found: a root is no entry of its own.
    pub(crate) fn is_there(&self, added: &Added) -> bool {
        !added.gone && (added.place & FOLDER == 0 || self.inside(added.place) != NO_PARENT)
    }

    /// Whether so much changed that the index should be built again, from [`Index::tree`].
    pub fn is_worn(&self) -> bool {
        self.wears(0)
    }

    /// Whether it would be with `more` changes.
    pub(crate) fn wears(&self, more: usize) -> bool {
        self.gone_count + self.added.len() + more > MOST_CHANGES
    }

    pub fn is_changed(&self) -> bool {
        self.gone_count + self.added.len() + self.stamps.len() > 0
    }

    fn added_at(&self, entry: EntryId) -> Option<&Added> {
        self.added.get((entry as usize).checked_sub(self.entries)?)
    }

    fn place(&self, entry: EntryId) -> u32 {
        match self.added_at(entry) {
            Some(added) => added.place,
            None => (self.base().place.get(entry as usize).copied()).unwrap_or(0),
        }
    }

    pub fn is_folder(&self, entry: EntryId) -> bool {
        self.place(entry) & FOLDER != 0
    }

    /// The entry's name as it is on disk: UTF-8, or on Linux whatever bytes it has.
    pub fn name(&self, entry: EntryId) -> &[u8] {
        match self.added_at(entry) {
            Some(added) => &added.name,
            None => {
                let base = self.base();
                base.original(base.name_of(entry as usize))
            }
        }
    }

    /// When it was last changed, in seconds since 1970; 0 for a folder.
    pub fn modified(&self, entry: EntryId) -> u32 {
        match self.added_at(entry) {
            Some(added) => added.modified,
            None => (self.base().modified.get(entry as usize).copied()).unwrap_or(0),
        }
    }

    /// The folder the entry is in.
    pub fn folder_of(&self, entry: EntryId) -> u32 {
        self.inside(self.place(entry))
    }

    pub(crate) fn inside(&self, place: u32) -> u32 {
        match place & FOLDER {
            0 => place,
            _ => self.parent(place & !FOLDER),
        }
    }

    pub(crate) fn added_folder(&self, folder: u32) -> Option<&AddedFolder> {
        self.added_folders
            .get((folder as usize).checked_sub(self.folders)?)
    }

    pub(crate) fn parent(&self, folder: u32) -> u32 {
        match self.added_folder(folder) {
            Some(added) => added.parent,
            None => (self
                .file
                .numbers(Column::FolderParent)
                .get(folder as usize)
                .copied())
            .unwrap_or(NO_PARENT),
        }
    }

    pub(crate) fn folder_name(&self, folder: u32) -> &[u8] {
        match self.added_folder(folder) {
            Some(added) => &self.added[added.entry as usize].name,
            None => {
                let base = self.base();
                let name = base.folder_name.get(folder as usize).copied();
                base.original(name.unwrap_or(u32::MAX) as usize)
            }
        }
    }

    /// The whole path of the entry, with `separator` between folders.
    pub fn path(&self, entry: EntryId, separator: u8) -> Vec<u8> {
        let mut path = self.folder_path(self.folder_of(entry), separator);
        join(&mut path, self.name(entry), separator);
        path
    }

    /// Its path, to open it by.
    pub fn path_of(&self, entry: EntryId) -> PathBuf {
        os::path_of(self.path(entry, os::SEPARATOR))
    }

    pub fn folder_path(&self, folder: u32, separator: u8) -> Vec<u8> {
        let mut names = Vec::new();
        let mut at = folder;
        // A damaged file could name a folder its own parent.
        while at != NO_PARENT && names.len() < 1024 {
            names.push(self.folder_name(at));
            at = self.parent(at);
        }
        let mut path = Vec::with_capacity(names.iter().map(|name| name.len() + 1).sum());
        for name in names.iter().rev() {
            join(&mut path, name, separator);
        }
        path
    }

    /// Every folder there still is, with its stamp.
    pub fn folders(&self) -> impl Iterator<Item = (u32, i64)> + '_ {
        let base = self.base();
        let built = (0..base.folders()).filter_map(move |folder| {
            let stamp = base.folder_stamp.get(folder).copied().unwrap_or(0);
            let id = folder as u32;
            (!bit(&self.gone_folders, folder))
                .then(|| (id, self.stamps.get(&id).copied().unwrap_or(stamp)))
        });
        let count = base.folders() as u32;
        let added = self.added_folders.iter().enumerate();
        built.chain(added.filter_map(move |(at, folder)| {
            (!self.added[folder.entry as usize].gone).then_some((count + at as u32, folder.stamp))
        }))
    }

    /// The file system's number for a folder (`TreeFolder::number`).
    pub fn number(&self, folder: u32) -> u64 {
        match self.added_folder(folder) {
            Some(added) => added.number,
            None => (self.base().folder_number.get(folder as usize).copied()).unwrap_or(0),
        }
    }

    /// The entries in `folder`.
    pub fn children(&self, folder: u32) -> Vec<EntryId> {
        let base = self.base();
        let built =
            (base.children(folder).iter().copied()).filter(|&entry| !self.is_gone(entry as usize));
        let count = base.entries() as u32;
        let added = (self.added.iter().enumerate())
            .filter(|(_, added)| !added.gone && self.inside(added.place) == folder)
            .map(|(at, _)| count + at as u32);
        built.chain(added).collect()
    }

    pub(crate) fn has_folder(&self, folder: u32) -> bool {
        match self.added_folder(folder) {
            Some(added) => !self.added[added.entry as usize].gone,
            None => !bit(&self.gone_folders, folder as usize),
        }
    }

    /// The folders nothing else leads to.
    pub(crate) fn roots(&self) -> Vec<u32> {
        // Everything under a root comes after it, and then the next root.
        let base = self.base();
        let count = base.folders() as u32;
        let mut at = 0;
        let built = std::iter::from_fn(|| {
            let root = (at < count).then_some(at)?;
            at = base.under(root).end.max(root + 1);
            Some(root)
        });
        let added = (self.added_folders.iter().zip(count..))
            .filter(|(folder, _)| folder.parent == NO_PARENT)
            .map(|(_, id)| id);
        (built.chain(added))
            .filter(|&root| self.has_folder(root))
            .collect()
    }

    /// The folder at `path`, if it is in the index.
    pub(crate) fn folder_at(&self, path: &Path) -> Option<u32> {
        self.roots().into_iter().find_map(|root| {
            let root_path = os::path_of(self.folder_name(root).to_vec());
            let mut rest = path.strip_prefix(root_path).ok()?.iter();
            rest.try_fold(root, |folder, name| {
                let children = self.children(folder).into_iter();
                let mut folders = children.filter(|&entry| self.is_folder(entry));
                let entry = folders.find(|&entry| self.name(entry) == name.as_encoded_bytes())?;
                Some(self.place(entry) & !FOLDER)
            })
        })
    }

    /// The entry is gone from the disk, and with a folder everything under it.
    pub fn remove(&mut self, entry: EntryId) {
        let place = self.place(entry);
        self.bury(entry);
        if place & FOLDER != 0 {
            self.remove_folder(place & !FOLDER);
        }
    }

    /// `folder` is no longer in the index, nor anything under it. Its entry stays, which a root has none of.
    pub(crate) fn remove_folder(&mut self, folder: u32) {
        if let Some(entry) = self.added_folder(folder).map(|folder| folder.entry) {
            self.added[entry as usize].gone = true;
        }
        let file = Arc::clone(&self.file);
        let base = Base::new(&file);
        let under = base.under(folder);
        for below in under.clone() {
            self.gone_folders[below as usize / 64] |= 1 << (below % 64);
            for &child in base.children(below) {
                self.bury(child);
            }
        }
        // An added folder comes after the one it is in, so one pass reaches all of them.
        let count = base.folders() as u32;
        let mut buried: Vec<u32> = vec![folder];
        for at in 0..self.added.len() {
            let added = &self.added[at];
            let inside = self.inside(added.place);
            if !added.gone && (under.contains(&inside) || buried.contains(&inside)) {
                if added.place & FOLDER != 0 && added.place & !FOLDER >= count {
                    buried.push(added.place & !FOLDER);
                }
                self.added[at].gone = true;
            }
        }
    }

    fn bury(&mut self, entry: EntryId) {
        let entry = entry as usize;
        let count = self.entries;
        if entry >= count {
            if let Some(added) = self.added.get_mut(entry - count) {
                added.gone = true;
            }
        } else if !bit(&self.gone, entry) {
            self.gone[entry / 64] |= 1 << (entry % 64);
            self.gone_count += 1;
        }
    }

    pub fn set_stamp(&mut self, folder: u32, stamp: i64) {
        let count = self.folders;
        match (folder as usize).checked_sub(count) {
            None => {
                self.stamps.insert(folder, stamp);
            }
            Some(at) => {
                if let Some(added) = self.added_folders.get_mut(at) {
                    added.stamp = stamp;
                }
            }
        }
    }

    /// A file found in `folder`.
    pub fn add_file(&mut self, folder: u32, name: &[u8], modified: u32, now: u32) {
        self.add(folder, folder, name, modified, now.saturating_sub(modified));
    }

    /// A folder found in `folder`; its number in the index.
    pub fn add_folder(&mut self, folder: u32, name: &[u8], stamp: i64, number: u64) -> u32 {
        let id = (self.folders + self.added_folders.len()) as u32;
        self.added_folders.push(AddedFolder {
            parent: folder,
            entry: self.added.len() as u32,
            stamp,
            number,
        });
        self.add(folder, id | FOLDER, name, 0, 30 * 24 * 60 * 60);
        id
    }

    fn add(&mut self, folder: u32, place: u32, name: &[u8], modified: u32, age: u32) {
        let folded = Folded::new(name);
        let mut above = 0;
        let mut at = folder;
        for _ in 0..1024 {
            let parent = self.parent(at);
            if parent == NO_PARENT {
                break;
            }
            above += rank::folder(&Folded::new(self.folder_name(at)).text);
            at = parent;
        }
        self.added.push(Added {
            name: name.into(),
            rank: rank::entry(rank::name(&folded.text), above, age),
            folded,
            place,
            modified,
            gone: false,
        });
    }

    /// Everything in the index as if read from the disk just now, to build it again.
    pub fn tree(&self) -> Tree {
        let base = self.base();
        let mut tree = Tree::default();
        let mut numbers = HashMap::new();
        for (folder, stamp) in self.folders() {
            let parent = match self.parent(folder) {
                NO_PARENT => NO_PARENT,
                parent => match numbers.get(&parent) {
                    Some(&number) => number,
                    None => continue,
                },
            };
            let to = tree.folder(parent, self.folder_name(folder), stamp, self.number(folder));
            numbers.insert(folder, to);
        }
        for name in 0..base.names() {
            for entry in base.entries_of(name) {
                let place = base.place[entry];
                if place & FOLDER == 0
                    && !self.is_gone(entry)
                    && let Some(&folder) = numbers.get(&place)
                {
                    let modified = base.modified.get(entry).copied().unwrap_or(0);
                    tree.file(folder, base.original(name), modified);
                }
            }
        }
        for added in self.added.iter().filter(|added| !added.gone) {
            if added.place & FOLDER == 0
                && let Some(&folder) = numbers.get(&added.place)
            {
                tree.file(folder, &added.name, added.modified);
            }
        }
        tree
    }
}

pub(crate) fn join(path: &mut Vec<u8>, name: &[u8], separator: u8) {
    if !path.is_empty() && path.last() != Some(&separator) {
        path.push(separator);
    }
    path.extend_from_slice(name);
}
