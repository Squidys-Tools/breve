//! Reading folders, as fast as each system allows: a whole folder in one call, with its files' dates.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(target_os = "linux", path = "linux.rs")]
mod system;

#[cfg(windows)]
pub(crate) mod journal;

pub use system::{SEPARATOR, built_in_drives, drives};
pub(crate) use system::{
    free_unused, is_hidden, join, list, lower_priority, other_drives, path_of, stamp, stores,
};

/// A file or folder in a [`Listing`].
#[derive(Clone, Debug, Default)]
pub struct Item {
    pub(crate) name: (u32, u32),
    pub folder: bool,
    pub hidden: bool,
    /// In seconds since 1970; 0 for a folder.
    pub modified: u32,
}

/// What is in one folder.
#[derive(Debug, Default)]
pub struct Listing {
    text: Vec<u8>,
    pub items: Vec<Item>,
    /// `TreeFolder::stamp` and `number` of the folder itself.
    pub stamp: i64,
    pub number: u64,
}

impl Listing {
    fn clear(&mut self) {
        self.text.clear();
        self.items.clear();
        self.stamp = 0;
        self.number = 0;
    }

    fn push(&mut self, name: &[u8], item: Item) {
        let start = self.text.len() as u32;
        self.text.extend_from_slice(name);
        self.items.push(Item {
            name: (start, name.len() as u32),
            ..item
        });
    }

    pub fn name(&self, item: &Item) -> &[u8] {
        &self.text[item.name.0 as usize..][..item.name.1 as usize]
    }
}

/// A stamp this young may stand for more than one change: files made within one tick of the file
/// system's clock share it. It is kept as 0, so the folder is read once more next time.
fn settled(stamp: i64, age: std::time::Duration) -> i64 {
    match age.as_secs() {
        0 | 1 => 0,
        _ => stamp,
    }
}
