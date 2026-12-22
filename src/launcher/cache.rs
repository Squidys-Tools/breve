//! Where the launcher keeps its index and icons between runs.

use std::path::PathBuf;

use crate::config;

/// The launcher's folder, `breve\launcher` in the user's data folder unless `BREVE_LAUNCHER` says
/// otherwise. A run with `BREVE_STATE` set is scripted and has none, as with clipboard history.
pub(super) fn folder() -> Option<PathBuf> {
    config::get().launcher.clone()
}
