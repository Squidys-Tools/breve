//! What an Explorer selection comes to once each selected item has given its filesystem path, or
//! failed to: the files, nothing, or only items with no file behind them (This PC, the Recycle
//! Bin, a library), which Quick convert can't take.

use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selected {
    Files(Vec<PathBuf>),
    Nothing,
    /// Items were selected, and none of them is a file or folder on disk.
    Virtual,
}

impl Selected {
    /// From each selected item's filesystem path, `None` where it has none. The items with a
    /// real path win; virtual ones are dropped.
    pub fn from_items(items: impl IntoIterator<Item = Option<String>>) -> Selected {
        let mut saw_items = false;
        let mut files = Vec::new();
        for item in items {
            saw_items = true;
            if let Some(path) = item
                && !path.trim().is_empty()
                && !is_virtual(&path)
            {
                files.push(PathBuf::from(path));
            }
        }
        match (files.is_empty(), saw_items) {
            (false, _) => Selected::Files(files),
            (true, true) => Selected::Virtual,
            (true, false) => Selected::Nothing,
        }
    }
}

/// A shell path that names no file: a `::{CLSID}` parsing name, a `shell:::` one, a virtual
/// folder's display name, or a drive's hidden recycle folder.
pub fn is_virtual(path: &str) -> bool {
    let path = path.trim().to_ascii_lowercase().replace('/', "\\");
    let leaf = path.rsplit('\\').next().unwrap_or(&path);
    path.starts_with("::")
        || path.starts_with("shell:::")
        || ["this pc", "recycle bin"].contains(&path.as_str())
        || ["recycle bin", "$recycle.bin"].contains(&leaf)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some(path: &str) -> Option<String> {
        Some(path.to_owned())
    }

    #[test]
    fn virtual_paths_are_told_from_real_names() {
        for path in [
            "::{645FF040-5081-101B-9F08-00AA002F954E}",
            "shell:::{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
            "This PC",
            "Recycle Bin",
            r"C:\$Recycle.Bin",
            r"C:\Users\me\Desktop\$Recycle.Bin",
        ] {
            assert!(is_virtual(path), "{path}");
        }
        for path in [
            r"C:\Users\me\recycle-notes.txt",
            r"C:\Users\me\recycle\notes.txt",
            r"C:\Users\me\photo.png",
            r"\\server\share\This PC.txt",
        ] {
            assert!(!is_virtual(path), "{path}");
        }
    }

    #[test]
    fn files_win_over_the_virtual_items_beside_them() {
        assert_eq!(
            Selected::from_items([
                some("::{645FF040-5081-101B-9F08-00AA002F954E}"),
                None,
                some("  "),
                some(r"C:\Users\me\photo.png"),
            ]),
            Selected::Files(vec![PathBuf::from(r"C:\Users\me\photo.png")])
        );
    }

    #[test]
    fn only_virtual_items_are_not_nothing() {
        assert_eq!(Selected::from_items([some("This PC")]), Selected::Virtual);
        assert_eq!(Selected::from_items([None]), Selected::Virtual);
        assert_eq!(Selected::from_items([]), Selected::Nothing);
    }
}
