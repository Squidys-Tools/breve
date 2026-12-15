//! The installed apps the launcher lists: the desktop entries in each XDG data directory's
//! `applications`, the user's own first. An entry's id is its desktop file id
//! (`org.gnome.Nautilus.desktop`), which also finds its icon.

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use model::launcher::desktop::{self, App};
use model::launcher::{Entry, Kind};

/// Icon sizes apps install, largest first; `scalable` is tried before them.
const SIZES: [u32; 9] = [512, 256, 192, 128, 96, 64, 48, 32, 24];

pub fn installed() -> Vec<Entry> {
    let mut seen = HashSet::new();
    let mut entries = Vec::new();
    for dir in data_dirs() {
        let mut files = Vec::new();
        desktop_files(&dir.join("applications"), &mut files);
        for (id, file) in files {
            if !seen.insert(id.clone()) {
                continue;
            }
            if let Some(app) = read(&file) {
                entries.push(Entry {
                    id,
                    name: app.name,
                    kind: Kind::App,
                    path: Some(file),
                });
            }
        }
    }
    entries
}

/// The app a desktop file describes, if the launcher lists it here.
pub(crate) fn read(file: &Path) -> Option<App> {
    let text = std::fs::read_to_string(file).ok()?;
    let current = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let desktops: Vec<&str> = current.split(':').collect();
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()));
    desktop::parse(&text, &desktops, locale.as_deref())
}

/// The icon file of the app with this desktop file id, about `size` pixels.
pub(crate) fn icon_file(id: &str, size: u32) -> Option<PathBuf> {
    let file = data_dirs()
        .into_iter()
        .map(|dir| dir.join("applications").join(id))
        .find(|file| file.is_file())?;
    let icon = read(&file)?.icon?;
    let named = Path::new(&icon);
    if named.is_absolute() {
        return named.is_file().then(|| named.to_path_buf());
    }
    themed(&icon, size)
}

/// `name` in the hicolor theme, every app's fallback: the smallest size not under `size`, else
/// the largest there is, then the old `pixmaps` folder.
fn themed(name: &str, size: u32) -> Option<PathBuf> {
    let dirs = data_dirs();
    let at = |folder: &str, extension: &str| {
        dirs.iter()
            .map(|dir| dir.join(format!("icons/hicolor/{folder}/apps/{name}.{extension}")))
            .find(|file| file.is_file())
    };
    let fits = SIZES.iter().rev().filter(|&&side| side >= size);
    let smaller = SIZES.iter().filter(|&&side| side < size);
    fits.chain(smaller)
        .find_map(|side| at(&format!("{side}x{side}"), "png"))
        .or_else(|| at("scalable", "svg"))
        .or_else(|| {
            ["png", "svg"]
                .into_iter()
                .flat_map(|extension| {
                    dirs.iter()
                        .map(move |dir| dir.join(format!("pixmaps/{name}.{extension}")))
                })
                .find(|file| file.is_file())
        })
}

/// `$XDG_DATA_HOME`, then `$XDG_DATA_DIRS` (`/usr/local/share:/usr/share` when unset).
fn data_dirs() -> Vec<PathBuf> {
    let var = |name: &str| std::env::var_os(name);
    let shared = var("XDG_DATA_DIRS")
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| OsString::from("/usr/local/share:/usr/share"));
    super::data_home(var)
        .into_iter()
        .chain(std::env::split_paths(&shared))
        .collect()
}

/// The `.desktop` files under `dir`, by desktop file id: the path below `dir` with `/` as `-`.
fn desktop_files(dir: &Path, found: &mut Vec<(String, PathBuf)>) {
    let mut pending = vec![(dir.to_path_buf(), String::new())];
    while let Some((folder, prefix)) = pending.pop() {
        let Ok(read) = std::fs::read_dir(&folder) else {
            continue;
        };
        for item in read.flatten() {
            let path = item.path();
            let name = item.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                pending.push((path, format!("{prefix}{name}-")));
            } else if name.ends_with(".desktop") {
                found.push((format!("{prefix}{name}"), path));
            }
        }
    }
}
