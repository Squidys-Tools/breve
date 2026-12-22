//! *Quick convert* in the file managers' right-click menus, while the setting is on. Each file
//! manager reads its menu from files of its own kind in the user's folders, so nothing needs root
//! and an AppImage has it too. A file manager that isn't installed is left alone; one installed
//! later gets its entry at breve's next launch.

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::log::{LogErr, MissingOk};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    /// KDE's, Dolphin's among them.
    Kio,
    Nemo,
    /// The desktop-neutral kind PCManFM and PCManFM-Qt read.
    Pcmanfm,
    /// Under *Send To*: Thunar's own actions share one file the user edits.
    Thunar,
    /// Under *Scripts*.
    Nautilus,
    /// Under *Scripts*, as in the GNOME Files it was made from.
    Caja,
}

impl Menu {
    const ALL: [Menu; 6] = [
        Menu::Kio,
        Menu::Nemo,
        Menu::Pcmanfm,
        Menu::Thunar,
        Menu::Nautilus,
        Menu::Caja,
    ];

    fn programs(self) -> &'static [&'static str] {
        match self {
            Menu::Kio => &["dolphin", "krusader", "konqueror"],
            Menu::Nemo => &["nemo"],
            Menu::Pcmanfm => &["pcmanfm-qt", "pcmanfm"],
            Menu::Thunar => &["thunar"],
            Menu::Nautilus => &["nautilus"],
            Menu::Caja => &["caja"],
        }
    }

    /// Its file, in the user's `data` or `config` folder.
    fn file(self, data: &Path, config: &Path) -> PathBuf {
        match self {
            Menu::Kio => data.join("kio/servicemenus/breve-quick-convert.desktop"),
            Menu::Nemo => data.join("nemo/actions/breve-quick-convert.nemo_action"),
            Menu::Pcmanfm => data.join("file-manager/actions/breve-quick-convert.desktop"),
            Menu::Thunar => data.join("Thunar/sendto/breve-quick-convert.desktop"),
            // The file's name is the menu's label.
            Menu::Nautilus => data.join("nautilus/scripts/Quick convert"),
            Menu::Caja => config.join("caja/scripts/Quick convert"),
        }
    }

    fn text(self, exe: &str) -> String {
        let run = format!("\"{exe}\" --do quick-convert %F");
        match self {
            Menu::Kio => format!(
                "[Desktop Entry]\nType=Service\nMimeType=application/octet-stream;\n\
                 Actions=breveQuickConvert;\nX-KDE-Priority=TopLevel\n\n\
                 [Desktop Action breveQuickConvert]\nName=Quick convert\nIcon=breve\nExec={run}\n"
            ),
            Menu::Nemo => format!(
                "[Nemo Action]\nName=Quick convert\nComment=Convert, zip or extract with Breve\n\
                 Exec={run}\nIcon-Name=breve\nSelection=notnone\nExtensions=nodirs;\n\
                 Dependencies={exe};\n"
            ),
            Menu::Pcmanfm => format!(
                "[Desktop Entry]\nType=Action\nName=Quick convert\nIcon=breve\nProfiles=files;\n\n\
                 [X-Action-Profile files]\nMimeTypes=all/allfiles;\nExec={run}\n"
            ),
            Menu::Thunar => format!(
                "[Desktop Entry]\nType=Application\nName=Quick convert\nIcon=breve\n\
                 TryExec={exe}\nExec={run}\n"
            ),
            Menu::Nautilus | Menu::Caja => format!(
                "#!/bin/sh\nexec '{}' --do quick-convert \"$@\"\n",
                exe.replace('\'', r"'\''")
            ),
        }
    }
}

fn folders() -> Option<(PathBuf, PathBuf)> {
    Some((
        super::data_home(|name| std::env::var_os(name))?,
        crate::autostart::config_home()?,
    ))
}

fn installed(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

/// Give every file manager here the entry, starting `exe`.
pub fn add(exe: &Path) {
    write_all(exe, |_| true);
}

/// Give it to a file manager installed since, or one whose entry starts a breve that is gone.
pub fn refresh(exe: &Path) {
    write_all(exe, |there| {
        !started(there).is_some_and(|exe| Path::new(exe).exists())
    });
}

/// The breve an entry starts.
fn started(text: &str) -> Option<&str> {
    let line = (text.lines()).find_map(|line| {
        (line.strip_prefix("Exec=\"").map(|rest| (rest, '"')))
            .or_else(|| line.strip_prefix("exec '").map(|rest| (rest, '\'')))
    });
    line.and_then(|(rest, quote)| Some(rest.split_once(quote)?.0))
}

/// `stale` says of an entry that is there whether it is to be written again.
fn write_all(exe: &Path, stale: impl Fn(&str) -> bool) {
    let Some((data, config)) = folders() else {
        return;
    };
    for menu in Menu::ALL {
        let file = menu.file(&data, &config);
        if menu.programs().iter().any(|program| installed(program))
            && fs::read_to_string(&file).map_or(true, |there| stale(&there))
        {
            write(&file, &menu.text(&exe.to_string_lossy())).log_err();
        }
    }
}

pub fn remove() {
    let Some((data, config)) = folders() else {
        return;
    };
    for menu in Menu::ALL {
        (fs::remove_file(menu.file(&data, &config)).missing_ok()).log_err();
    }
}

/// Executable, which the scripts have to be, and which KDE asks of an entry outside the system's
/// own folders before it runs it.
fn write(file: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(file, text)?;
    fs::set_permissions(file, fs::Permissions::from_mode(0o755))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_entry_says_which_breve_it_starts() {
        for menu in Menu::ALL {
            let exe = "/opt/my apps/breve";
            assert_eq!(started(&menu.text(exe)), Some(exe), "{menu:?}");
        }
        assert_eq!(started("[Desktop Entry]\n"), None);
    }
}
