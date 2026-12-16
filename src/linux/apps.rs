//! The installed apps the launcher lists: the desktop entries in each XDG data directory's
//! `applications`, the user's own first. An entry's id is its desktop file id
//! (`org.gnome.Nautilus.desktop`), which also finds its icon in the desktop's icon theme.

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use model::launcher::desktop::{self, App};
use model::launcher::icon_theme::{self, Theme};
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
                    quick: app.actions.into_iter().map(|action| action.name).collect(),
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
    let icon = read(&desktop_file(id)?)?.icon?;
    let named = Path::new(&icon);
    if named.is_absolute() {
        return named.is_file().then(|| named.to_path_buf());
    }
    themed_icon(&icon, size)
}

/// The icon file named `name` in the desktop's icon theme, or among the loose pixmaps.
pub(crate) fn themed_icon(name: &str, size: u32) -> Option<PathBuf> {
    in_theme(name, size).or_else(|| fallback(name, size))
}

/// The desktop file with this id (`firefox.desktop`), where the data directories keep it.
pub(crate) fn desktop_file(id: &str) -> Option<PathBuf> {
    data_dirs()
        .into_iter()
        .map(|dir| dir.join("applications").join(id))
        .find(|file| file.is_file())
}

/// `name` in the desktop's icon theme or a theme it inherits, hicolor last, by each theme's
/// `index.theme`.
fn in_theme(name: &str, size: u32) -> Option<PathBuf> {
    let roots = icon_roots();
    let mut pending: Vec<String> = current_theme().into_iter().collect();
    pending.push("hicolor".to_owned());
    let mut seen = HashSet::new();
    while !pending.is_empty() {
        let theme_name = pending.remove(0);
        if !seen.insert(theme_name.clone()) {
            continue;
        }
        let Some(theme) = roots
            .iter()
            .find_map(|root| {
                std::fs::read_to_string(root.join(&theme_name).join("index.theme")).ok()
            })
            .map(|text| Theme::parse(&text))
        else {
            continue;
        };
        for folder in theme.folders_for(size) {
            for root in &roots {
                for extension in ["png", "svg"] {
                    let file = root
                        .join(&theme_name)
                        .join(folder)
                        .join(format!("{name}.{extension}"));
                    if file.is_file() {
                        return Some(file);
                    }
                }
            }
        }
        let inherited = theme.inherits.into_iter().filter(|name| name != "hicolor");
        let at = pending.len().saturating_sub(1);
        pending.splice(at..at, inherited);
    }
    None
}

/// Where icon themes live: `~/.icons`, then each data directory's `icons`.
fn icon_roots() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".icons"));
    home.into_iter()
        .chain(data_dirs().into_iter().map(|dir| dir.join("icons")))
        .collect()
}

/// The desktop's icon theme, read once: KDE's from `kdeglobals`, else GTK's `settings.ini`, else
/// GNOME's setting.
fn current_theme() -> Option<String> {
    static THEME: OnceLock<Option<String>> = OnceLock::new();
    THEME
        .get_or_init(|| {
            let config = crate::autostart::config_home();
            let read = |file: &str| {
                let path = config.as_ref()?.join(file);
                std::fs::read_to_string(path).ok()
            };
            let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
            let kde = desktop.split(':').any(|name| name == "KDE");
            let from_kde =
                || read("kdeglobals").and_then(|text| icon_theme::from_kdeglobals(&text));
            let from_gtk = || {
                read("gtk-3.0/settings.ini").and_then(|text| icon_theme::from_gtk_settings(&text))
            };
            let from_gnome = || {
                let output = Command::new("gsettings")
                    .args(["get", "org.gnome.desktop.interface", "icon-theme"])
                    .output()
                    .ok()
                    .filter(|output| output.status.success())?;
                icon_theme::from_gsettings(&String::from_utf8_lossy(&output.stdout))
            };
            if kde {
                from_kde().or_else(from_gtk)
            } else {
                from_gtk().or_else(from_gnome)
            }
        })
        .clone()
}

/// Without a theme's index: hicolor's usual folders, the smallest size not under `size`, else the
/// largest there is, then the old `pixmaps` folder.
fn fallback(name: &str, size: u32) -> Option<PathBuf> {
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
pub(super) fn data_dirs() -> Vec<PathBuf> {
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
