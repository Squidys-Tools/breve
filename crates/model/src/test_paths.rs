//! Paths for tests that must read the same on Windows and Linux. Written with `/`, they are
//! rooted at `C:\` on Windows and at `/` elsewhere.

use std::path::PathBuf;

/// The absolute path `path` (which starts with `/`): `/a/b.txt` is `C:\a\b.txt` on Windows.
pub(crate) fn abs(path: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(format!("C:{}", path.replace('/', r"\")))
    } else {
        PathBuf::from(path)
    }
}

/// `path` as a probe for "the same file, named in another case": capitals where Windows ignores
/// case, unchanged where names are exact.
pub(crate) fn recased(path: &str) -> String {
    if cfg!(windows) {
        path.to_uppercase()
    } else {
        path.to_owned()
    }
}
