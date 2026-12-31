//! Catching up with the disk. Adding, removing or renaming anything changes its folder's stamp, so
//! only folders whose stamp moved are read again, and where a drive keeps a journal of its changes
//! (NTFS) the journal says which those are without looking at any.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::crawl::{Pace, crawl, is_cache};
use crate::index::{Index, join};
use crate::os::{self, Listing};
use crate::scope::Rules;
use crate::tree::{NO_PARENT, Tree};

/// Folders looked at by a thread at a time.
const CHUNK: usize = 512;

/// The folders of `folders` (each with its known stamp) that changed since.
pub(crate) fn changed(index: &Index, folders: &[(u32, i64)], pace: Pace) -> Vec<u32> {
    let next = AtomicUsize::new(0);
    let changed = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..pace.threads() {
            scope.spawn(|| {
                pace.start_thread();
                let mut mine = Vec::new();
                loop {
                    let start = next.fetch_add(CHUNK, Ordering::Relaxed);
                    let Some(chunk) = folders.get(start..) else {
                        break;
                    };
                    let mut paths = Paths::new(index);
                    for &(folder, stamp) in &chunk[..chunk.len().min(CHUNK)] {
                        // One that is gone changed the folder it was in, which tells.
                        if os::stamp(paths.of(folder)).is_ok_and(|now| now != stamp || now == 0) {
                            mine.push(folder);
                        }
                    }
                }
                let mut changed = changed.lock().unwrap_or_else(|err| err.into_inner());
                changed.append(&mut mine);
            });
        }
    });
    let mut changed = changed.into_inner().unwrap_or_else(|err| err.into_inner());
    changed.sort_unstable();
    changed
}

/// Makes the paths of folders given in the index's order, each mostly the last one's neighbour.
struct Paths<'a> {
    index: &'a Index,
    path: Vec<u8>,
    /// The folders `path` is made of, and its length up to and with each.
    folders: Vec<(u32, usize)>,
    current: PathBuf,
}

impl<'a> Paths<'a> {
    fn new(index: &'a Index) -> Paths<'a> {
        Paths {
            index,
            path: Vec::new(),
            folders: Vec::new(),
            current: PathBuf::new(),
        }
    }

    fn of(&mut self, folder: u32) -> &Path {
        let parent = self.index.parent(folder);
        while self.folders.last().is_some_and(|&(last, _)| last != parent) {
            self.folders.pop();
        }
        match self.folders.last() {
            Some(&(_, length)) => {
                self.path.truncate(length);
                join(
                    &mut self.path,
                    self.index.folder_name(folder),
                    os::SEPARATOR,
                );
            }
            None => self.path = self.index.folder_path(folder, os::SEPARATOR),
        }
        self.folders.push((folder, self.path.len()));
        self.current = os::path_of(self.path.clone());
        &self.current
    }
}

/// Read `folders` again and make the index say what they have now, until `stop` is set. Whether it
/// changed.
pub(crate) fn reread(
    index: &mut Index,
    folders: &[u32],
    rules: &Rules,
    stop: &AtomicBool,
    now: u32,
) -> io::Result<bool> {
    let mut listing = Listing::default();
    let mut any = false;
    for &folder in folders {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        // One left out since is still on the disk.
        if !index.has_folder(folder) {
            continue;
        }
        let path = os::path_of(index.folder_path(folder, os::SEPARATOR));
        if os::list(&path, &mut listing).is_err() {
            continue;
        }
        index.set_stamp(folder, listing.stamp);
        any |= update(index, folder, &path, &listing, rules, stop, now)?;
    }
    Ok(any)
}

fn update(
    index: &mut Index,
    folder: u32,
    path: &Path,
    listing: &Listing,
    rules: &Rules,
    stop: &AtomicBool,
    now: u32,
) -> io::Result<bool> {
    let children = index.children(folder);
    let mut known: HashMap<Vec<u8>, u32> = (children.into_iter())
        .map(|entry| (index.name(entry).to_vec(), entry))
        .collect();
    let mut fresh = Vec::new();
    if !is_cache(rules, listing) {
        for item in &listing.items {
            let name = listing.name(item);
            if !rules.takes(path, item, name) {
                continue;
            }
            // The same name on something else, or a file changed since: it is taken out and added.
            let same = known.get(name).is_some_and(|&entry| {
                index.is_folder(entry) == item.folder && index.modified(entry) == item.modified
            });
            if same {
                known.remove(name);
            } else {
                fresh.push(item);
            }
        }
    }
    let any = !known.is_empty() || !fresh.is_empty();
    for entry in known.into_values() {
        index.remove(entry);
    }
    for item in fresh {
        let name = listing.name(item);
        if item.folder {
            let tree = crawl(&[os::join(path, name)], rules, stop, u32::MAX as usize)?;
            graft(index, folder, Some(name), &tree, now);
        } else {
            index.add_file(folder, name, item.modified, now);
        }
    }
    Ok(any)
}

/// Add a folder that wasn't there, with everything read under it. Without a `name` it is a root,
/// whose name in the tree is its own.
pub(crate) fn graft(index: &mut Index, folder: u32, name: Option<&[u8]>, tree: &Tree, now: u32) {
    let mut numbers = Vec::with_capacity(tree.folders.len());
    for found in &tree.folders {
        let (parent, name) = match found.parent {
            NO_PARENT => (folder, name.unwrap_or(tree.text(found.name))),
            parent => (numbers[parent as usize], tree.text(found.name)),
        };
        numbers.push(index.add_folder(parent, name, found.stamp, found.number));
    }
    for file in &tree.files {
        let folder = numbers[file.folder as usize];
        index.add_file(folder, tree.text(file.name), file.modified, now);
    }
}
