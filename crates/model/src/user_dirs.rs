//! `user-dirs.dirs`, where Linux desktops keep the user's own folders (Downloads, Pictures, …)
//! under the names the locale gave them. Each line is `XDG_<NAME>_DIR="$HOME/path"` or an
//! absolute `"/path"`; nothing else is valid, so nothing else is read.

/// The folder named `name` (`DOWNLOAD`, `PICTURES`) in `file`, with `$HOME` as `home`.
pub fn user_dir(file: &str, name: &str, home: &str) -> Option<String> {
    let key = format!("XDG_{name}_DIR=");
    let value = file
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .find_map(|line| line.strip_prefix(&key))?;
    let path = value.strip_prefix('"')?.strip_suffix('"')?;
    let path = path.replace("\\\"", "\"");
    if let Some(rest) = path.strip_prefix("$HOME") {
        return match rest {
            "" | "/" => None,
            _ if rest.starts_with('/') => Some(format!("{home}{rest}")),
            _ => None,
        };
    }
    path.starts_with('/').then_some(path)
}

#[cfg(test)]
mod tests {
    use super::user_dir;

    const FILE: &str = r#"# This file is written by xdg-user-dirs-update
# If you want to change or add directories, just edit the line you're
# interested in. All local changes will be retained on the next run.
XDG_DESKTOP_DIR="$HOME/Desktop"
XDG_DOWNLOAD_DIR="$HOME/Téléchargements"
XDG_PICTURES_DIR="/data/pictures"
XDG_MUSIC_DIR="$HOME/"
XDG_VIDEOS_DIR="relative"
"#;

    #[test]
    fn reads_a_folder_under_home_in_its_own_language() {
        assert_eq!(
            user_dir(FILE, "DOWNLOAD", "/home/ana").as_deref(),
            Some("/home/ana/Téléchargements")
        );
    }

    #[test]
    fn reads_an_absolute_folder() {
        assert_eq!(
            user_dir(FILE, "PICTURES", "/home/ana").as_deref(),
            Some("/data/pictures")
        );
    }

    #[test]
    fn home_itself_relative_paths_and_missing_names_are_not_folders() {
        assert_eq!(user_dir(FILE, "MUSIC", "/home/ana"), None);
        assert_eq!(user_dir(FILE, "VIDEOS", "/home/ana"), None);
        assert_eq!(user_dir(FILE, "TEMPLATES", "/home/ana"), None);
    }

    #[test]
    fn a_commented_line_is_skipped() {
        let file = "# XDG_DOWNLOAD_DIR=\"/old\"\nXDG_DOWNLOAD_DIR=\"/new\"\n";
        assert_eq!(user_dir(file, "DOWNLOAD", "/h").as_deref(), Some("/new"));
    }
}
