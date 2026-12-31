//! What was read from the disk: folders and the files in them, before it is made into an index.

/// No folder above: a root of the index.
pub const NO_PARENT: u32 = u32::MAX;

/// A name inside [`Tree::text`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Name {
    start: u32,
    length: u32,
}

impl Name {
    pub fn of(self, text: &[u8]) -> &[u8] {
        let start = self.start as usize;
        &text[start..start + self.length as usize]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TreeFolder {
    /// Always an earlier folder of the tree, or [`NO_PARENT`].
    pub parent: u32,
    /// The folder's own name; a root's is its whole path.
    pub name: Name,
    /// The folder's modification stamp when it was listed, as the system counts it: it changes when
    /// anything is added to, removed from or renamed in the folder. 0 always looks changed.
    pub stamp: i64,
    /// The file system's number for the folder, which its change journal speaks in; 0 if unknown.
    pub number: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct TreeFile {
    pub folder: u32,
    pub name: Name,
    /// When it was last changed, in seconds since 1970.
    pub modified: u32,
}

/// Folders and files as they were found, their names in one buffer.
#[derive(Clone, Debug, Default)]
pub struct Tree {
    pub text: Vec<u8>,
    pub folders: Vec<TreeFolder>,
    pub files: Vec<TreeFile>,
}

impl Tree {
    pub fn text(&self, name: Name) -> &[u8] {
        name.of(&self.text)
    }

    pub fn intern(&mut self, name: &[u8]) -> Name {
        let start = self.text.len() as u32;
        self.text.extend_from_slice(name);
        Name {
            start,
            length: name.len() as u32,
        }
    }

    pub fn folder(&mut self, parent: u32, name: &[u8], stamp: i64, number: u64) -> u32 {
        let name = self.intern(name);
        self.folders.push(TreeFolder {
            parent,
            name,
            stamp,
            number,
        });
        self.folders.len() as u32 - 1
    }

    pub fn file(&mut self, folder: u32, name: &[u8], modified: u32) {
        let name = self.intern(name);
        self.files.push(TreeFile {
            folder,
            name,
            modified,
        });
    }

    /// Add everything in `other`, whose roots stay roots. Together they must have less than 4 GB of
    /// names.
    pub(crate) fn append(&mut self, other: Tree) {
        let text = self.text.len() as u32;
        let folders = self.folders.len() as u32;
        let moved = |name: Name| Name {
            start: name.start + text,
            ..name
        };
        self.text.extend_from_slice(&other.text);
        self.folders
            .extend(other.folders.into_iter().map(|folder| TreeFolder {
                parent: match folder.parent {
                    NO_PARENT => NO_PARENT,
                    parent => parent + folders,
                },
                name: moved(folder.name),
                ..folder
            }));
        self.files
            .extend(other.files.into_iter().map(|file| TreeFile {
                folder: file.folder + folders,
                name: moved(file.name),
                ..file
            }));
    }

    pub fn len(&self) -> usize {
        self.folders.len() + self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.folders.is_empty()
    }
}
