//! Breve's entries in the file managers' right-click menus, each while its setting is on. Each file
//! manager reads its menu from files of its own kind in the user's folders, so nothing needs root
//! and an AppImage has it too. A file manager that isn't installed is left alone; one installed
//! later gets its entry at breve's next launch.

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::log::{LogErr, MissingOk};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    QuickConvert,
    /// Parks the files on the ledge, as Explorer's *Send to* does.
    SendTo,
}

impl Entry {
    /// What its files are named after.
    fn id(self) -> &'static str {
        match self {
            Entry::QuickConvert => "breve-quick-convert",
            Entry::SendTo => "breve-send-to",
        }
    }

    fn label(self, menu: Menu) -> &'static str {
        match self {
            Entry::QuickConvert => "Quick convert",
            Entry::SendTo => match menu {
                Menu::Thunar => "Breve",
                Menu::Kio | Menu::Nemo | Menu::Pcmanfm | Menu::Nautilus | Menu::Caja => {
                    "Send to Breve"
                }
            },
        }
    }

    fn comment(self) -> &'static str {
        match self {
            Entry::QuickConvert => "Convert, zip or extract with Breve",
            Entry::SendTo => "Park on Breve's ledge",
        }
    }

    /// What goes between the exe and the files.
    fn words(self) -> &'static str {
        match self {
            Entry::QuickConvert => "--do quick-convert ",
            Entry::SendTo => "",
        }
    }

    /// Whether folders have it too.
    fn takes_folders(self) -> bool {
        match self {
            Entry::QuickConvert => false,
            Entry::SendTo => true,
        }
    }

    /// Whether any file manager has it.
    pub fn is_there(self) -> bool {
        folders().is_some_and(|(data, config)| {
            (Menu::ALL.iter()).any(|menu| menu.file(self, &data, &config).exists())
        })
    }

    /// Give it to every file manager here, starting `exe`.
    pub fn add(self, exe: &Path) {
        self.write_all(exe, |_| true);
    }

    /// Give it to a file manager installed since, or one whose entry starts a breve that is gone.
    pub fn refresh(self, exe: &Path) {
        self.write_all(exe, |there| {
            !started(there).is_some_and(|exe| Path::new(exe).exists())
        });
    }

    /// `stale` says of an entry that is there whether it is to be written again.
    fn write_all(self, exe: &Path, stale: impl Fn(&str) -> bool) {
        let Some((data, config)) = folders() else {
            return;
        };
        for menu in Menu::ALL {
            let file = menu.file(self, &data, &config);
            if menu.programs().iter().any(|program| installed(program))
                && fs::read_to_string(&file).map_or(true, |there| stale(&there))
            {
                write(&file, &menu.text(self, &exe.to_string_lossy())).log_err();
            }
        }
    }

    pub fn remove(self) {
        let Some((data, config)) = folders() else {
            return;
        };
        for menu in Menu::ALL {
            (fs::remove_file(menu.file(self, &data, &config)).missing_ok()).log_err();
        }
    }
}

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

    /// The entry's file, in the user's `data` or `config` folder.
    fn file(self, entry: Entry, data: &Path, config: &Path) -> PathBuf {
        let id = entry.id();
        match self {
            Menu::Kio => data.join(format!("kio/servicemenus/{id}.desktop")),
            Menu::Nemo => data.join(format!("nemo/actions/{id}.nemo_action")),
            Menu::Pcmanfm => data.join(format!("file-manager/actions/{id}.desktop")),
            Menu::Thunar => data.join(format!("Thunar/sendto/{id}.desktop")),
            // The file's name is the menu's label.
            Menu::Nautilus => data.join("nautilus/scripts").join(entry.label(self)),
            Menu::Caja => config.join("caja/scripts").join(entry.label(self)),
        }
    }

    fn text(self, entry: Entry, exe: &str) -> String {
        let (id, name, words) = (entry.id(), entry.label(self), entry.words());
        let run = format!("\"{exe}\" {words}%F");
        match self {
            Menu::Kio => {
                let folders = if entry.takes_folders() {
                    "inode/directory;"
                } else {
                    ""
                };
                format!(
                    "[Desktop Entry]\nType=Service\nMimeType=application/octet-stream;{folders}\n\
                     Actions={id};\nX-KDE-Priority=TopLevel\n\n\
                     [Desktop Action {id}]\nName={name}\nIcon=breve\nExec={run}\n"
                )
            }
            Menu::Nemo => {
                let kinds = if entry.takes_folders() {
                    "any"
                } else {
                    "nodirs"
                };
                format!(
                    "[Nemo Action]\nName={name}\nComment={}\nExec={run}\nIcon-Name=breve\n\
                     Selection=notnone\nExtensions={kinds};\nDependencies={exe};\n",
                    entry.comment()
                )
            }
            Menu::Pcmanfm => {
                let kinds = if entry.takes_folders() {
                    "all/all"
                } else {
                    "all/allfiles"
                };
                format!(
                    "[Desktop Entry]\nType=Action\nName={name}\nIcon=breve\nProfiles=files;\n\n\
                     [X-Action-Profile files]\nMimeTypes={kinds};\nExec={run}\n"
                )
            }
            Menu::Thunar => format!(
                "[Desktop Entry]\nType=Application\nName={name}\nIcon=breve\n\
                 TryExec={exe}\nExec={run}\n"
            ),
            Menu::Nautilus | Menu::Caja => format!(
                "#!/bin/sh\nexec '{}' {words}\"$@\"\n",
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

/// The breve an entry starts.
fn started(text: &str) -> Option<&str> {
    let line = (text.lines()).find_map(|line| {
        (line.strip_prefix("Exec=\"").map(|rest| (rest, '"')))
            .or_else(|| line.strip_prefix("exec '").map(|rest| (rest, '\'')))
    });
    line.and_then(|(rest, quote)| Some(rest.split_once(quote)?.0))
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
            for entry in [Entry::QuickConvert, Entry::SendTo] {
                let text = menu.text(entry, exe);
                assert_eq!(started(&text), Some(exe), "{menu:?} {entry:?}");
            }
        }
        assert_eq!(started("[Desktop Entry]\n"), None);
    }
}
