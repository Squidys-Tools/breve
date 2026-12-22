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
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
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
    /// A number for this choice: an index of another scope is built again.
    pub fn fingerprint(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        LEFT_OUT.hash(&mut hasher);
        hasher.finish()
    }

    /// The roots to read: none twice, or again inside another.
    pub fn outermost(&self) -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = Vec::new();
        let mut all = self.roots.clone();
        all.sort();
        for root in all {
            if !roots.iter().any(|outer| root.starts_with(outer)) {
                roots.push(root);
            }
        }
        roots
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

    /// Whether `item`, in `folder`, is indexed.
    pub fn takes(&self, folder: &Path, item: &Item, name: &[u8]) -> bool {
        if item.hidden && !self.scope.hidden {
            return false;
        }
        if !item.folder {
            return true;
        }
        if !self.scope.caches
            && LEFT_OUT
                .iter()
                .any(|left| name.eq_ignore_ascii_case(left.as_bytes()))
        {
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
            scope.outermost(),
            [PathBuf::from("/data"), PathBuf::from("/home/me")]
        );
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
