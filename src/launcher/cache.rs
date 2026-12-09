//! Where the launcher keeps its index and icons between runs.

use std::ffi::OsStr;
use std::path::PathBuf;

use crate::config;

/// The launcher's cache folder, `%LOCALAPPDATA%\breve\launcher`. A run with `BREVE_STATE`
/// set is scripted and keeps no cache, the safeguard clipboard history applies too.
pub(super) fn folder() -> Option<PathBuf> {
    resolve(
        config::get().state.is_some(),
        std::env::var_os("LOCALAPPDATA").as_deref(),
    )
}

fn resolve(scripted: bool, local_app_data: Option<&OsStr>) -> Option<PathBuf> {
    if scripted {
        return None;
    }
    Some(
        PathBuf::from(local_app_data?)
            .join("breve")
            .join("launcher"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripted_runs_keep_no_cache() {
        let local = OsStr::new(r"C:\Users\me\AppData\Local");
        assert_eq!(
            resolve(false, Some(local)),
            Some(PathBuf::from(r"C:\Users\me\AppData\Local\breve\launcher"))
        );
        assert_eq!(resolve(true, Some(local)), None);
        assert_eq!(resolve(false, None), None);
    }
}
