//! What is indexed: the folders and drives chosen, less what nobody looks for.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use crate::os::{self, Item};

/// Folders left out wherever they are: filled by programs, by the thousand.
const LEFT_OUT: [&str; 14] = [
    "node_modules",
    "__pycache__",
    "$recycle.bin",
    "system volume information",
    "lost+found",
    ".git",
    ".cache",
    ".npm",
    ".cargo",
    ".rustup",
    ".gradle",
    ".nuget",
    ".trash",
    ".venv",
];

/// In a folder whose contents can be made again (cachedir.org), such as cargo's `target`.
const CACHE_TAG: &[u8] = b"CACHEDIR.TAG";

/// Which files are indexed, as chosen in the settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scope {
    /// Folders and drives, with everything under them.
    pub roots: Vec<PathBuf>,
    /// Folders under those left out.
    pub without: Vec<PathBuf>,
    /// Hidden files and folders too.
    pub hidden: bool,
    /// Caches and dependencies too, which are left out wherever they are found.
    pub caches: bool,
}

impl Scope {
    /// A number for what is left out wherever it is. An index made with another is built again,
    /// since nothing tells where those files are; one of other folders is only brought up to them.
    pub(crate) fn fingerprint(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        (self.hidden, self.caches, LEFT_OUT).hash(&mut hasher);
        hasher.finish()
    }
}

/// A scope while it is read, with what it needs to know about the machine.
pub(crate) struct Rules {
    scope: Scope,
    /// Folders not gone into: those left out, and other drives mounted under a root.
    closed: HashSet<PathBuf>,
    closed_names: HashSet<Vec<u8>>,
}

impl Rules {
    pub fn new(scope: &Scope) -> Rules {
        let mut closed: HashSet<PathBuf> = scope.without.iter().cloned().collect();
        closed.extend(os::other_drives());
        if !scope.caches {
            closed.extend(os::stores());
        }
        for root in &scope.roots {
            closed.remove(root);
        }
        Rules {
            scope: scope.clone(),
            closed_names: (closed.iter())
                .filter_map(|path| Some(path.file_name()?.as_encoded_bytes().to_vec()))
                .collect(),
            closed,
        }
    }

    /// The roots to read: none twice, or again as a part of another.
    pub fn outermost(&self) -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = Vec::new();
        let mut all = self.scope.roots.clone();
        all.sort();
        for root in all {
            if !roots.iter().any(|outer| self.leads(outer, &root)) {
                roots.push(root);
            }
        }
        roots
    }

    /// The folders gone into by these rules or by `other`, and not by both.
    pub fn differently_closed<'a>(&'a self, other: &'a Rules) -> impl Iterator<Item = &'a Path> {
        (self.closed.symmetric_difference(&other.closed)).map(PathBuf::as_path)
    }

    /// Whether reading `outer` gets to `folder`: a home on a partition of its own is not read with
    /// the drive it is mounted in.
    fn leads(&self, outer: &Path, folder: &Path) -> bool {
        folder.starts_with(outer)
            && (folder.ancestors())
                .take_while(|above| *above != outer)
                .all(|above| self.enters(above))
    }

    fn enters(&self, folder: &Path) -> bool {
        let name = folder.file_name().unwrap_or_default().as_encoded_bytes();
        !self.closed.contains(folder)
            && !self.is_left_out(name)
            && (self.scope.hidden || !os::is_hidden(folder))
    }

    fn is_left_out(&self, name: &[u8]) -> bool {
        !self.scope.caches
            && LEFT_OUT
                .iter()
                .any(|left| name.eq_ignore_ascii_case(left.as_bytes()))
    }

    /// Whether `item`, in `folder`, is indexed.
    pub fn takes(&self, folder: &Path, item: &Item, name: &[u8]) -> bool {
        if item.hidden && !self.scope.hidden {
            return false;
        }
        if !item.folder {
            return true;
        }
        if self.is_left_out(name) {
            return false;
        }
        !(self.closed_names.contains(name) && self.closed.contains(&os::join(folder, name)))
    }

    /// Whether what is in a folder holding a file of this name is left out.
    pub fn is_cache_tag(&self, name: &[u8]) -> bool {
        !self.scope.caches && name == CACHE_TAG
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(folder: bool, hidden: bool) -> Item {
        Item {
            folder,
            hidden,
            ..Item::default()
        }
    }

    #[test]
    fn a_root_inside_another_is_read_once() {
        let scope = Scope {
            roots: ["/data/work", "/home/me", "/data", "/data"]
                .map(PathBuf::from)
                .to_vec(),
            ..Scope::default()
        };
        assert_eq!(
            Rules::new(&scope).outermost(),
            [PathBuf::from("/data"), PathBuf::from("/home/me")]
        );
    }

    #[test]
    fn a_root_another_does_not_get_to_is_read_itself() {
        let inner = ["/a/old/keep", "/a/.config", "/a/node_modules/mine"].map(PathBuf::from);
        let mut scope = Scope {
            roots: inner.iter().cloned().chain(["/a".into()]).collect(),
            without: vec!["/a/old".into()],
            ..Scope::default()
        };
        assert_eq!(Rules::new(&scope).outermost().len(), 4);
        scope.without.clear();
        scope.hidden = true;
        scope.caches = true;
        assert_eq!(Rules::new(&scope).outermost(), [PathBuf::from("/a")]);
    }

    #[test]
    fn hidden_files_caches_and_folders_left_out_are_not_taken() {
        let mut scope = Scope {
            roots: vec!["/home/me".into()],
            without: vec!["/home/me/old".into()],
            ..Scope::default()
        };
        let home = Path::new("/home/me");
        let rules = Rules::new(&scope);
        assert!(rules.takes(home, &item(true, false), b"documents"));
        assert!(!rules.takes(home, &item(true, false), b"old"));
        assert!(rules.takes(Path::new("/home/me/work"), &item(true, false), b"old"));
        assert!(!rules.takes(home, &item(true, false), b"node_modules"));
        assert!(rules.takes(home, &item(false, false), b"node_modules"));
        assert!(!rules.takes(home, &item(false, true), b".bashrc"));
        let before = scope.fingerprint();
        scope.hidden = true;
        assert_ne!(before, scope.fingerprint());
        assert!(Rules::new(&scope).takes(home, &item(false, true), b".bashrc"));
    }
}
