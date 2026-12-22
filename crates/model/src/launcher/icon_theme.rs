//! Freedesktop icon themes, for an app's or a file's icon in the desktop's own theme: a theme's
//! `index.theme` (which folders hold which sizes, and the themes it falls back to) and where each
//! desktop names its theme.

const THINGS: [&str; 3] = ["Applications", "MimeTypes", "Places"];

/// One theme's folders and fallbacks, as its `index.theme` lists them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Theme {
    pub inherits: Vec<String>,
    folders: Vec<Folder>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Folder {
    path: String,
    /// Pixels: `Size` times `Scale`.
    size: u32,
    min: u32,
    max: u32,
    /// Of apps, of kinds of files, or of folders, rather than of a toolbar's buttons.
    is_of_things: bool,
}

impl Theme {
    pub fn parse(text: &str) -> Theme {
        let mut theme = Theme::default();
        let mut listed: Vec<String> = Vec::new();
        let mut section = String::new();
        let mut keys: Vec<(String, Vec<(String, String)>)> = Vec::new();
        for line in text.lines().map(str::trim) {
            if let Some(name) = line
                .strip_prefix('[')
                .and_then(|line| line.strip_suffix(']'))
            {
                section = name.to_owned();
                keys.push((section.clone(), Vec::new()));
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            if section == "Icon Theme" {
                let names = || {
                    value
                        .split(',')
                        .map(str::trim)
                        .filter(|name| !name.is_empty())
                };
                match key {
                    "Inherits" => theme.inherits = names().map(str::to_owned).collect(),
                    "Directories" | "ScaledDirectories" => {
                        listed.extend(names().map(str::to_owned));
                    }
                    _ => {}
                }
            } else if let Some((_, pairs)) = keys.last_mut() {
                pairs.push((key.to_owned(), value.to_owned()));
            }
        }
        for path in listed {
            let Some((_, pairs)) = keys.iter().find(|(name, _)| *name == path) else {
                continue;
            };
            let get = |wanted: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| key == wanted)
                    .map(|(_, value)| value.as_str())
            };
            let number = |wanted: &str| get(wanted).and_then(|value| value.parse::<u32>().ok());
            let Some(size) = number("Size") else {
                continue;
            };
            let scale = number("Scale").unwrap_or(1).max(1);
            let (min, max) = match get("Type").unwrap_or("Threshold") {
                "Fixed" => (size, size),
                "Scalable" => (
                    number("MinSize").unwrap_or(size),
                    number("MaxSize").unwrap_or(size),
                ),
                _ => {
                    let threshold = number("Threshold").unwrap_or(2);
                    (size.saturating_sub(threshold), size + threshold)
                }
            };
            theme.folders.push(Folder {
                path,
                size: size * scale,
                min: min * scale,
                max: max * scale,
                is_of_things: get("Context").is_none_or(|context| THINGS.contains(&context)),
            });
        }
        theme
    }

    /// The folders that may hold the icon of an app or a kind of file, the best for `size` pixels first: those whose
    /// range takes it, then the nearest larger, and only then the smaller, which would be blurred.
    pub fn folders_for(&self, size: u32) -> Vec<&str> {
        let mut folders: Vec<&Folder> = self
            .folders
            .iter()
            .filter(|folder| folder.is_of_things)
            .collect();
        folders.sort_by_key(|folder| {
            let distance = (folder.min.saturating_sub(size)).max(size.saturating_sub(folder.max));
            (folder.max < size, distance, folder.size.abs_diff(size))
        });
        folders
            .into_iter()
            .map(|folder| folder.path.as_str())
            .collect()
    }
}

/// KDE's icon theme, from `kdeglobals`: `Theme` under `[Icons]`.
pub fn from_kdeglobals(text: &str) -> Option<String> {
    value_in(text, "Icons", "Theme")
}

/// GTK's, from `gtk-3.0/settings.ini`: `gtk-icon-theme-name` under `[Settings]`.
pub fn from_gtk_settings(text: &str) -> Option<String> {
    value_in(text, "Settings", "gtk-icon-theme-name")
}

/// GNOME's, from what `gsettings get org.gnome.desktop.interface icon-theme` prints: `'Adwaita'`.
pub fn from_gsettings(output: &str) -> Option<String> {
    let name = output.trim().trim_matches('\'');
    (!name.is_empty()).then(|| name.to_owned())
}

fn value_in(text: &str, group: &str, wanted: &str) -> Option<String> {
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            inside = name == group;
            continue;
        }
        if inside
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == wanted
        {
            let value = value.trim().trim_matches('"');
            return (!value.is_empty()).then(|| value.to_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = "[Icon Theme]\nName=Papirus\nInherits=breeze,hicolor\n\
        Directories=16x16/apps,48x48/apps,48x48@2/apps,64x64/apps,scalable/apps,48x48/actions,8x8/places\n\n\
        [16x16/apps]\nSize=16\nContext=Applications\nType=Fixed\n\n\
        [48x48/apps]\nSize=48\nContext=Applications\nType=Fixed\n\n\
        [48x48@2/apps]\nSize=48\nScale=2\nContext=Applications\nType=Fixed\n\n\
        [64x64/apps]\nSize=64\nContext=Applications\n\n\
        [scalable/apps]\nSize=16\nMinSize=16\nMaxSize=512\nContext=Applications\nType=Scalable\n\n\
        [48x48/actions]\nSize=48\nContext=Actions\nType=Fixed\n\n\
        [8x8/places]\nSize=8\nContext=Places\nType=Fixed\n";

    #[test]
    fn a_themes_fallbacks_and_folders_are_read() {
        let theme = Theme::parse(INDEX);
        assert_eq!(theme.inherits, ["breeze", "hicolor"]);
        assert!(!theme.folders_for(48).contains(&"48x48/actions"));
    }

    #[test]
    fn folders_that_take_the_size_come_first_then_the_nearest_larger() {
        let theme = Theme::parse(INDEX);
        assert_eq!(
            theme.folders_for(48),
            [
                "48x48/apps",
                "scalable/apps",
                "64x64/apps",
                "48x48@2/apps",
                "16x16/apps",
                "8x8/places"
            ]
        );
        assert_eq!(
            theme.folders_for(96)[..2],
            ["48x48@2/apps", "scalable/apps"]
        );
        assert_eq!(theme.folders_for(1024)[0], "scalable/apps");
    }

    #[test]
    fn each_desktop_names_its_theme() {
        let kde = "[General]\nTheme=x\n\n[Icons]\nTheme=breeze-dark\n";
        assert_eq!(from_kdeglobals(kde).as_deref(), Some("breeze-dark"));
        let gtk = "[Settings]\ngtk-theme-name=Adwaita\ngtk-icon-theme-name = Papirus\n";
        assert_eq!(from_gtk_settings(gtk).as_deref(), Some("Papirus"));
        assert_eq!(from_gsettings("'Yaru'\n").as_deref(), Some("Yaru"));
        assert_eq!(from_gsettings("''\n"), None);
        assert_eq!(from_kdeglobals("[General]\nTheme=x\n"), None);
    }
}
