//! The index kept on disk between runs, and kept true to the drives it is of.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::builder;
use crate::crawl::{Pace, crawl, gently};
use crate::index::Index;
use crate::layout::Bytes;
use crate::os;
use crate::refresh::{changed, graft, reread};
use crate::scope::{Rules, Scope};
use crate::tree::{NO_PARENT, Tree};

/// The index files' names start so, then when each was built. A mapped file can't be replaced on
/// Windows, so each index gets a new one and the older ones go when nothing has them open.
const NAME: &str = "files-";

/// What is kept in the index beside the files themselves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Note {
    /// `Scope::fingerprint` of the scope the index is of, and its folders.
    rules: u64,
    roots: Vec<PathBuf>,
    without: Vec<PathBuf>,
    /// For each drive with a journal, where it was when the drive was last read.
    places: Vec<Place>,
}

/// A place in a drive's journal of changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    pub drive: String,
    pub journal: u64,
    pub next: i64,
}

impl Note {
    fn new(scope: &Scope, places: Vec<Place>) -> Note {
        Note {
            rules: scope.fingerprint(),
            roots: scope.roots.clone(),
            without: scope.without.clone(),
            places,
        }
    }

    /// The scope the index is of, given one with the same rules.
    fn scope(&self, like: &Scope) -> Scope {
        Scope {
            roots: self.roots.clone(),
            without: self.without.clone(),
            ..*like
        }
    }

    /// Parts that each end in a zero byte, which no path has, and say by their first what they are.
    fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut part = |kind: u8, text: &[u8]| {
            bytes.push(kind);
            bytes.extend_from_slice(text);
            bytes.push(0);
        };
        part(b'=', self.rules.to_string().as_bytes());
        for root in &self.roots {
            part(b'+', root.as_os_str().as_encoded_bytes());
        }
        for without in &self.without {
            part(b'-', without.as_os_str().as_encoded_bytes());
        }
        for place in &self.places {
            let text = format!("{} {} {}", place.journal, place.next, place.drive);
            part(b'@', text.as_bytes());
        }
        bytes
    }

    fn from_bytes(bytes: &[u8]) -> Option<Note> {
        let mut note = Note::default();
        let mut parts = bytes.strip_suffix(&[0])?.split(|&byte| byte == 0);
        let rules = parts.next()?.strip_prefix(b"=")?;
        note.rules = std::str::from_utf8(rules).ok()?.parse().ok()?;
        for part in parts {
            let (kind, text) = part.split_first()?;
            match kind {
                b'+' => note.roots.push(os::path_of(text.to_vec())),
                b'-' => note.without.push(os::path_of(text.to_vec())),
                b'@' => note.places.push(Place::parse(text)?),
                _ => return None,
            }
        }
        Some(note)
    }
}

impl Place {
    fn parse(text: &[u8]) -> Option<Place> {
        let mut parts = std::str::from_utf8(text).ok()?.splitn(3, ' ');
        Some(Place {
            journal: parts.next()?.parse().ok()?,
            next: parts.next()?.parse().ok()?,
            drive: parts.next()?.to_owned(),
        })
    }
}

/// An index of one scope, with the folder it is kept in.
pub struct Library {
    folder: Option<PathBuf>,
    scope: Scope,
    note: Note,
    index: Option<Arc<Index>>,
    /// There are more files than an index can number, so the drives are not read again.
    is_too_much: bool,
}

fn now() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.as_secs() as u32)
}

impl Library {
    /// The index last kept in `folder`, to be brought to `scope` by [`Self::refresh`]; with no folder,
    /// it is kept in memory only.
    pub fn open(folder: Option<PathBuf>, scope: Scope) -> Library {
        let mut library = Library {
            note: Note::new(&scope, Vec::new()),
            folder,
            scope,
            index: None,
            is_too_much: false,
        };
        let Some(newest) = library.kept().pop() else {
            return library;
        };
        if let Ok(index) = map(&newest)
            && let Some(note) = Note::from_bytes(index.file().note())
            && note.rules == library.note.rules
        {
            library.note = note;
            library.index = Some(Arc::new(index));
        }
        library
    }

    pub fn scope(&self) -> &Scope {
        &self.scope
    }

    /// Index these places from the next [`Self::refresh`] on.
    pub fn set_scope(&mut self, scope: Scope) {
        if scope.fingerprint() != self.note.rules {
            *self = Library::open(self.folder.take(), scope);
            return;
        }
        self.scope = scope;
        self.is_too_much = false;
    }

    /// Whether there are more files than it can index. With fewer places it can again.
    pub fn is_too_much(&self) -> bool {
        self.is_too_much
    }

    /// The index as it is; None until [`Self::refresh`] first read the drives.
    pub fn index(&self) -> Option<Arc<Index>> {
        self.index.clone()
    }

    /// Bring the index up to the drives as they are now, building it if there is none. Whether it
    /// changed. Nothing changes once `stop` is set.
    pub fn refresh(&mut self, pace: Pace, stop: &AtomicBool) -> io::Result<bool> {
        let rules = Rules::new(&self.scope);
        if self.is_too_much {
            return Ok(false);
        }
        let Some(index) = &self.index else {
            return self.build(&rules, stop);
        };
        let mut next = Index::clone(index);
        let was = Rules::new(&self.note.scope(&self.scope));
        let (roots, had) = (rules.outermost(), next.roots());
        let is_root = |index: &Index, folder: u32| {
            roots.contains(&os::path_of(index.folder_name(folder).to_vec()))
        };
        let mut any = false;
        for &root in had.iter().filter(|&&root| !is_root(index, root)) {
            next.remove_folder(root);
            any = true;
        }
        let folders: Vec<(u32, i64)> = next.folders().collect();
        let (mut dirty, places) = self.dirty(&next, &folders, pace);
        // The folder that one is in tells whether it is read or not.
        dirty.extend(
            (rules.differently_closed(&was)).filter_map(|closed| next.folder_at(closed.parent()?)),
        );
        dirty.sort_unstable();
        dirty.dedup();
        any |= reread(&mut next, &dirty, &rules, stop, now())
            .inspect_err(|_| self.is_too_much = true)?;
        let new: Vec<PathBuf> = (roots.iter())
            .filter(|root| next.folder_at(root).is_none())
            .cloned()
            .collect();
        let tree = match new.is_empty() {
            true => Tree::default(),
            false => crawl(&new, &rules, stop, u32::MAX as usize)
                .inspect_err(|_| self.is_too_much = true)?,
        };
        if stop.load(Ordering::Relaxed) {
            return Ok(false);
        }
        any |= !tree.is_empty();
        let note = Note::new(&self.scope, places);
        if next.wears(tree.len()) && !tree.is_empty() {
            self.note = note;
            let mut whole = next.tree();
            drop(next);
            if whole.text.len() + tree.text.len() > u32::MAX as usize {
                self.is_too_much = true;
                return Err(builder::too_many());
            }
            whole.append(tree);
            self.replace(whole)?;
            return Ok(true);
        }
        graft(&mut next, NO_PARENT, None, &tree, now());
        self.note = note;
        self.index = Some(Arc::new(next));
        Ok(any)
    }

    /// Put the changes since the index was built into it, once there are enough to matter. Slower
    /// than a refresh, and nobody needs to wait for it. Whether it did.
    pub fn tidy(&mut self) -> io::Result<bool> {
        match &self.index {
            Some(index) if index.is_worn() && !self.is_too_much => {
                let tree = index.tree();
                self.replace(tree)?;
                Ok(true)
            }
            Some(_) | None => Ok(false),
        }
    }

    fn build(&mut self, rules: &Rules, stop: &AtomicBool) -> io::Result<bool> {
        // Read before the drives, so what changes meanwhile is looked at next time.
        self.note = Note::new(&self.scope, places(&self.scope));
        let tree = crawl(&rules.outermost(), rules, stop, u32::MAX as usize)
            .inspect_err(|_| self.is_too_much = true)?;
        if stop.load(Ordering::Relaxed) {
            return Ok(false);
        }
        self.replace(tree)?;
        Ok(true)
    }

    fn replace(&mut self, tree: Tree) -> io::Result<()> {
        let note = self.note.to_bytes();
        let folder = self.folder.as_deref();
        let built = gently(|| match folder {
            Some(folder) => save(folder, tree, &note),
            None => Index::build(tree, now(), &note),
        })
        .flatten();
        os::free_unused();
        let built = built.inspect_err(|err| {
            self.is_too_much = err.kind() == io::ErrorKind::FileTooLarge;
        })?;
        self.index = Some(Arc::new(built));
        let mut old = self.kept();
        old.pop();
        for file in old {
            // One still mapped by a search under way goes the next time.
            fs::remove_file(file).ok();
        }
        Ok(())
    }

    /// The index files in the folder, oldest first.
    fn kept(&self) -> Vec<PathBuf> {
        let Some(entries) = (self.folder.as_deref()).and_then(|folder| fs::read_dir(folder).ok())
        else {
            return Vec::new();
        };
        let built = |path: &Path| -> Option<u64> {
            let name = path.file_name()?.to_str()?;
            name.strip_prefix(NAME)?.strip_suffix(".idx")?.parse().ok()
        };
        let mut kept: Vec<(u64, PathBuf)> = (entries.flatten())
            .filter_map(|entry| Some((built(&entry.path())?, entry.path())))
            .collect();
        kept.sort();
        kept.into_iter().map(|(_, path)| path).collect()
    }

    /// The folders to read again, and where each journal is now.
    #[cfg(not(windows))]
    fn dirty(&self, index: &Index, folders: &[(u32, i64)], pace: Pace) -> (Vec<u32>, Vec<Place>) {
        (changed(index, folders, pace), Vec::new())
    }

    #[cfg(windows)]
    fn dirty(&self, index: &Index, folders: &[(u32, i64)], pace: Pace) -> (Vec<u32>, Vec<Place>) {
        os::journal::dirty(
            index,
            folders,
            &self.note.places,
            places(&self.scope),
            |rest| changed(index, rest, pace),
        )
    }
}

#[cfg(not(windows))]
fn places(_: &Scope) -> Vec<Place> {
    Vec::new()
}

#[cfg(windows)]
fn places(scope: &Scope) -> Vec<Place> {
    os::journal::places(&Rules::new(scope).outermost())
}

fn map(file: &Path) -> io::Result<Index> {
    let file = fs::File::open(file)?;
    // SAFETY: an index file is written under another name first and never changed after, and only
    // breve has reason to touch it.
    Index::open(Bytes::Mapped(unsafe { memmap2::Mmap::map(&file)? }))
}

/// Write the index and open it from there, so its memory is the system's to take back.
fn save(folder: &Path, tree: Tree, note: &[u8]) -> io::Result<Index> {
    fs::create_dir_all(folder)?;
    let built = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.as_millis());
    let file = folder.join(format!("{NAME}{built}.idx"));
    let unfinished = file.with_extension("tmp");
    builder::write(tree, now(), note, fs::File::create(&unfinished)?).inspect_err(|_| {
        fs::remove_file(&unfinished).ok();
    })?;
    fs::rename(&unfinished, &file)?;
    map(&file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_read_back() {
        let note = Note {
            rules: 7,
            roots: vec!["/home/me".into(), "/a b".into()],
            without: vec!["/home/me/old".into()],
            places: vec![Place {
                drive: r"C:\My Drive".into(),
                journal: 9,
                next: -1,
            }],
        };
        assert_eq!(Note::from_bytes(&note.to_bytes()), Some(note));
        assert_eq!(Note::from_bytes(b"x"), None);
    }
}
