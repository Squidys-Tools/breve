//! Where the launcher keeps its index and icons between runs.

use std::path::{Path, PathBuf};

use crate::config;

/// The launcher's cache folder, `breve\launcher` in the user's data folder. A run with `BREVE_STATE`
/// set is scripted and keeps no cache, the safeguard clipboard history applies too.
pub(super) fn folder() -> Option<PathBuf> {
    resolve(
        config::get().state.is_some(),
        crate::os::data_home(|name| std::env::var_os(name)).as_deref(),
    )
}

fn resolve(scripted: bool, data_home: Option<&Path>) -> Option<PathBuf> {
    if scripted {
        return None;
    }
    Some(data_home?.join("breve").join("launcher"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripted_runs_keep_no_cache() {
        let local = model::test_paths::host(r"C:\Users\me\AppData\Local");
        let local = local.as_path();
        assert_eq!(
            resolve(false, Some(local)),
            Some(local.join("breve").join("launcher"))
        );
        assert_eq!(resolve(true, Some(local)), None);
        assert_eq!(resolve(false, None), None);
    }
}
