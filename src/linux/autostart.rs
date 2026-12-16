//! breve's saved settings and starting at login, on Linux.
//!
//! The settings keep the shape they have in the Windows registry, a string value `name` under
//! a key, so shared code names them once. A key is a JSON file of its values:
//! `Software\breve` is `$XDG_CONFIG_HOME/breve/settings.json`. Starting at login is an XDG
//! autostart entry.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// One read-modify-write of a key's file at a time.
static WRITING: Mutex<()> = Mutex::new(());

const DESKTOP_ENTRY: &str = "breve.desktop";

/// A string value under a key, as on Windows.
pub struct RegString<'a> {
    key: &'a str,
    name: &'a str,
}

impl<'a> RegString<'a> {
    pub const fn new(key: &'a str, name: &'a str) -> Self {
        Self { key, name }
    }
}

impl RegString<'_> {
    pub fn value(&self) -> Option<String> {
        read(&file_of(self.key)?).remove(self.name)
    }

    pub fn set(&self, value: &str) -> io::Result<()> {
        let file = file_of(self.key).ok_or(io::ErrorKind::NotFound)?;
        let _writing = WRITING
            .lock()
            .map_err(|_| io::Error::other("settings lock poisoned"))?;
        let mut values = read(&file);
        values.insert(self.name.to_owned(), value.to_owned());
        write(&file, &values)
    }

    /// Delete the value. Succeeds if it was already absent.
    pub fn remove(&self) -> io::Result<()> {
        let Some(file) = file_of(self.key) else {
            return Ok(());
        };
        let _writing = WRITING
            .lock()
            .map_err(|_| io::Error::other("settings lock poisoned"))?;
        let mut values = read(&file);
        if values.remove(self.name).is_none() {
            return Ok(());
        }
        write(&file, &values)
    }
}

pub(crate) fn config_home() -> Option<PathBuf> {
    match std::env::var_os("XDG_CONFIG_HOME").filter(|dir| !dir.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir)),
        None => std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")),
    }
}

/// `Software\breve\Droplets` is `breve/Droplets/settings.json` in the config folder.
fn file_of(key: &str) -> Option<PathBuf> {
    let relative = key.strip_prefix(r"Software\").unwrap_or(key);
    let mut file = config_home()?;
    file.extend(relative.split('\\').filter(|part| !part.is_empty()));
    Some(file.join("settings.json"))
}

fn read(file: &Path) -> BTreeMap<String, String> {
    fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Written whole beside it and moved over it, so a crash never leaves half a file.
fn write(file: &Path, values: &BTreeMap<String, String>) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let partial = file.with_extension("json.partial");
    fs::write(
        &partial,
        serde_json::to_vec_pretty(values).map_err(io::Error::other)?,
    )?;
    fs::rename(&partial, file)
}

/// Delete a key and its values. Succeeds if it was already gone.
#[cfg(test)]
pub fn remove_key(key: &str) -> io::Result<()> {
    let Some(file) = file_of(key) else {
        return Ok(());
    };
    match fs::remove_file(&file) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(err),
    }
    // The key's folder goes too when nothing else is in it.
    if let Some(dir) = file.parent()
        && fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_none())
    {
        fs::remove_dir(dir)?;
    }
    Ok(())
}

fn desktop_entry() -> Option<PathBuf> {
    Some(config_home()?.join("autostart").join(DESKTOP_ENTRY))
}

/// The exe an autostart entry starts, if it is breve's.
fn started_exe() -> Option<PathBuf> {
    let text = fs::read_to_string(desktop_entry()?).ok()?;
    let exec = text.lines().find_map(|line| line.strip_prefix("Exec="))?;
    Some(exe_in(exec))
}

/// The `Exec` line's command: the exe, quoted so a path with spaces works.
pub fn command_for(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

/// The exe path inside a command line (quoted, or the whole string if it isn't).
pub fn exe_in(command: &str) -> PathBuf {
    let command = command.trim();
    match command.strip_prefix('"') {
        Some(rest) => PathBuf::from(rest.split('"').next().unwrap_or(rest)),
        None => PathBuf::from(command),
    }
}

pub fn is_enabled() -> bool {
    started_exe().is_some()
}

pub fn enable(exe: &Path) -> io::Result<()> {
    let entry = desktop_entry().ok_or(io::ErrorKind::NotFound)?;
    if let Some(dir) = entry.parent() {
        fs::create_dir_all(dir)?;
    }
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=Breve\nExec={}\nX-GNOME-Autostart-enabled=true\n",
        command_for(exe)
    );
    fs::write(entry, text)
}

pub fn disable() -> io::Result<()> {
    let Some(entry) = desktop_entry() else {
        return Ok(());
    };
    match fs::remove_file(entry) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// If starting at login is on but points at an exe that no longer exists, point it at this one.
pub fn refresh(exe: &Path) {
    if let Some(started) = started_exe()
        && !started.exists()
        && let Err(err) = enable(exe)
    {
        eprintln!("breve: could not update the start-at-login entry: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::LogErr;

    /// A scratch key of its own, gone afterwards.
    struct Scratch(String);

    impl Scratch {
        fn new(tag: &str) -> Self {
            Self(format!("Software\\breve-test-{}-{tag}", std::process::id()))
        }

        fn entry(&self) -> RegString<'_> {
            RegString::new(&self.0, "value")
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            remove_key(&self.0).log_err();
        }
    }

    #[test]
    fn set_read_overwrite_remove_round_trip() {
        let scratch = Scratch::new("roundtrip");
        let entry = scratch.entry();
        assert_eq!(entry.value(), None);
        entry.set("/opt/breve/breve").unwrap();
        assert_eq!(entry.value().as_deref(), Some("/opt/breve/breve"));
        entry.set("/usr/bin/breve").unwrap();
        assert_eq!(entry.value().as_deref(), Some("/usr/bin/breve"));
        // A second value under the key keeps the first.
        RegString::new(&scratch.0, "other").set("x").unwrap();
        assert_eq!(entry.value().as_deref(), Some("/usr/bin/breve"));
        entry.remove().unwrap();
        assert_eq!(entry.value(), None);
        remove_key(&scratch.0).unwrap();
        assert!(!file_of(&scratch.0).unwrap().exists());
        remove_key(&scratch.0).unwrap();
    }

    #[test]
    fn removing_an_absent_value_or_key_is_fine() {
        let scratch = Scratch::new("absent");
        scratch.entry().remove().unwrap();
        scratch.entry().set("x").unwrap();
        scratch.entry().remove().unwrap();
        scratch.entry().remove().unwrap();
    }

    #[test]
    fn a_key_is_a_file_in_the_config_folder() {
        let file = file_of(r"Software\breve\Droplets").unwrap();
        assert!(file.ends_with("breve/Droplets/settings.json"));
    }

    #[test]
    fn command_is_quoted_and_parses_back() {
        let exe = Path::new("/opt/my apps/breve");
        let command = command_for(exe);
        assert_eq!(command, "\"/opt/my apps/breve\"");
        assert_eq!(exe_in(&command), exe);
        assert_eq!(exe_in("/usr/bin/breve"), Path::new("/usr/bin/breve"));
    }
}
