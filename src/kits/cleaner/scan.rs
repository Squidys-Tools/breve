//! Cleaner's reading and moving, on a thread of its own: where `model::cleaner` says to look, how
//! big each place is, and sending the chosen ones to the trash.

use std::fs::{self, DirEntry};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use rayon::Scope;
use rayon::prelude::*;

use crate::log::LogErr;
use crate::os::cleaner;
use model::cleaner::{Found, Outcome, Report, Target, removable, targets};

/// What a scan has looked at so far, and whether it was asked to stop. The card reads it while the
/// scan runs.
#[derive(Default)]
pub(super) struct Tally {
    entries: AtomicU64,
    bytes: AtomicU64,
    stopped: AtomicBool,
}

impl Tally {
    pub(super) fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    /// Files and folders looked at, and the bytes they hold.
    pub(super) fn so_far(&self) -> (u64, u64) {
        (
            self.entries.load(Ordering::Relaxed),
            self.bytes.load(Ordering::Relaxed),
        )
    }

    fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    fn add(&self, bytes: u64) {
        self.entries.fetch_add(1, Ordering::Relaxed);
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
    }
}

/// Every place on this system that has something in it; nothing if `tally` was stopped.
pub(super) fn scan(tally: &Tally) -> Option<Report> {
    let (system, roots) = cleaner::system();
    let found = (targets(system, &roots).par_iter())
        .flat_map_iter(|target| places(target, tally))
        .collect();
    (!tally.is_stopped()).then(|| Report::new(found))
}

/// Move each of `places` to the trash, counting what left and what refused.
pub(super) fn clean(places: &[Found]) -> Outcome {
    let mut outcome = Outcome::default();
    for place in places {
        match removable(&place.path) {
            true => match cleaner::trash(&place.path) {
                Ok(()) => outcome.freed += place.bytes,
                Err(err) => {
                    crate::log(&format!("cleaner left {}: {err}", place.path.display()));
                    outcome.failed += 1;
                }
            },
            false => outcome.failed += 1,
        }
    }
    outcome
}

/// The entries inside `target`, each with its size.
fn places(target: &Target, tally: &Tally) -> Vec<Found> {
    let mut places = Vec::new();
    for folder in expand(&target.path) {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        let entries: Vec<DirEntry> = (entries.filter_map(|entry| entry.log_err()))
            .filter(|entry| !target.skip.iter().any(|name| entry.file_name() == *name))
            .collect();
        places.par_extend(entries.par_iter().map(|entry| Found {
            category: target.category,
            bytes: size(entry, tally),
            path: entry.path(),
        }));
    }
    places
}

/// `pattern` with each `*` replaced by every folder there is at that level.
fn expand(pattern: &Path) -> Vec<PathBuf> {
    let mut paths = vec![PathBuf::new()];
    for part in pattern.components() {
        if part.as_os_str() == "*" {
            paths = paths.iter().flat_map(|base| folders(base)).collect();
        } else {
            for path in &mut paths {
                path.push(part);
            }
        }
    }
    paths
}

fn folders(base: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(base) else {
        return Vec::new();
    };
    (entries.filter_map(Result::ok))
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect()
}

/// What `entry` holds. A link counts as itself and is never followed.
fn size(entry: &DirEntry, tally: &Tally) -> u64 {
    let total = AtomicU64::new(0);
    rayon::scope(|scope| count(scope, entry, &total, tally));
    total.into_inner()
}

/// Add `entry` to `total`, and each folder's entries as a job of its own, so a deep tree costs no
/// stack. A listing's metadata needs no lookup of its own on Windows, unlike `symlink_metadata`, which
/// opens every file; on Unix it is `lstat`, so links are not followed either way.
fn count<'scope>(
    scope: &Scope<'scope>,
    entry: &DirEntry,
    total: &'scope AtomicU64,
    tally: &'scope Tally,
) {
    if tally.is_stopped() {
        return;
    }
    let Ok(meta) = entry.metadata() else {
        return;
    };
    total.fetch_add(meta.len(), Ordering::Relaxed);
    tally.add(meta.len());
    if meta.is_dir() {
        let path = entry.path();
        scope.spawn(move |scope| {
            let Ok(entries) = fs::read_dir(&path) else {
                return;
            };
            for entry in entries.filter_map(Result::ok) {
                count(scope, &entry, total, tally);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::cleaner::Category;

    fn tree(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("breve-cleaner-{name}-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        for (file, bytes) in [
            ("Default/Cache/a", 10),
            ("Default/Cache/sub/b", 5),
            ("Profile 1/Cache/c", 20),
            ("Crashpad/Cache/skip-me", 7),
            ("Default/Other/d", 99),
        ] {
            let file = root.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, vec![0u8; bytes]).unwrap();
        }
        root
    }

    #[test]
    fn a_star_reaches_every_profile_and_a_place_is_what_its_folder_holds() {
        let root = tree("star");
        let target = Target {
            category: Category::Browsers,
            path: root.join("*/Cache"),
            skip: vec!["skip-me"],
        };
        let tally = Tally::default();
        let mut found: Vec<_> = places(&target, &tally)
            .into_iter()
            .map(|place| {
                (
                    place.path.strip_prefix(&root).unwrap().to_path_buf(),
                    place.bytes,
                )
            })
            .collect();
        found.sort();
        // A folder is its own size plus what is inside it; only a file's size is known exactly.
        let sizes: Vec<_> = found.iter().map(|(path, _)| path.clone()).collect();
        assert_eq!(
            sizes,
            [
                PathBuf::from("Default/Cache/a"),
                PathBuf::from("Default/Cache/sub"),
                PathBuf::from("Profile 1/Cache/c"),
            ]
        );
        assert_eq!(found[0].1, 10);
        assert!(found[1].1 >= 5, "a folder holds its files");
        let (entries, bytes) = tally.so_far();
        assert_eq!(entries, 4, "a, sub, sub/b and c");
        assert_eq!(bytes, found.iter().map(|(_, bytes)| bytes).sum::<u64>());

        tally.stop();
        assert!(places(&target, &tally).iter().all(|place| place.bytes == 0));
        fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_not_followed() {
        let root = tree("link");
        std::os::unix::fs::symlink(root.join("Default/Other"), root.join("Default/Cache/link"))
            .unwrap();
        let link = fs::read_dir(root.join("Default/Cache"))
            .unwrap()
            .map(Result::unwrap)
            .find(|entry| entry.file_name() == "link")
            .unwrap();
        assert!(size(&link, &Tally::default()) < 99);
        fs::remove_dir_all(&root).unwrap();
    }
}
