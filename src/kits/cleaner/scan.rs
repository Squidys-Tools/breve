//! Cleaner's reading and moving, on a thread of its own: where `model::cleaner` says to look, how
//! big each place is, and sending the chosen ones to the trash.

use std::fs;
use std::path::{Path, PathBuf};

use crate::log::LogErr;
use crate::os::cleaner;
use model::cleaner::{Found, Outcome, Report, Target, removable, targets};

/// Every place on this system that has something in it.
pub(super) fn scan() -> Report {
    let (system, roots) = cleaner::system();
    let found = targets(system, &roots).iter().flat_map(places).collect();
    Report::new(found)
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
fn places(target: &Target) -> Vec<Found> {
    let mut places = Vec::new();
    for folder in expand(&target.path) {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.filter_map(|entry| entry.log_err()) {
            if target.skip.iter().any(|name| entry.file_name() == *name) {
                continue;
            }
            let path = entry.path();
            places.push(Found {
                category: target.category,
                bytes: size(&path),
                path,
            });
        }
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

/// What `path` holds. A link counts as itself and is never followed.
fn size(path: &Path) -> u64 {
    let mut total = 0;
    let mut pending = vec![path.to_path_buf()];
    while let Some(path) = pending.pop() {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        total += meta.len();
        if meta.is_dir()
            && let Ok(entries) = fs::read_dir(&path)
        {
            pending.extend(entries.filter_map(Result::ok).map(|entry| entry.path()));
        }
    }
    total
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
        let mut found: Vec<_> = places(&target)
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
        fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_not_followed() {
        let root = tree("link");
        std::os::unix::fs::symlink(root.join("Default/Other"), root.join("Default/Cache/link"))
            .unwrap();
        assert!(size(&root.join("Default/Cache/link")) < 99);
        fs::remove_dir_all(&root).unwrap();
    }
}
