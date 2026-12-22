//! The shell's AppsFolder: every Start-menu shortcut and packaged app, as the launcher lists
//! them. Enumerating it asks the shell, so it runs on a worker thread with COM.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoTaskMemFree};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2, KF_FLAG_DEFAULT,
    SHGetKnownFolderItem, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};
use windows::core::{GUID, Interface, PWSTR};

use crate::os::with_com;
use model::launcher::{Entry, Kind};

/// `PKEY_Link_TargetParsingPath`: the file a shortcut starts.
const LINK_TARGET: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25),
    pid: 2,
};

/// Every app Start knows, in the shell's own order. Empty when the shell can't be asked.
pub fn installed() -> Vec<Entry> {
    with_com(COINIT_MULTITHREADED, || match enumerate() {
        Ok(entries) => entries,
        Err(err) => {
            eprintln!("breve: could not list the Start menu's apps: {err}");
            Vec::new()
        }
    })
}

fn enumerate() -> windows::core::Result<Vec<Entry>> {
    // SAFETY: the AppsFolder item and its enumerator are live COM objects for the whole loop.
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut entries = Vec::new();
        let mut seen = HashSet::new();
        loop {
            let mut slot = [None];
            let mut fetched = 0;
            items.Next(&mut slot, Some(&mut fetched))?;
            if fetched == 0 {
                break;
            }
            if let Some(item) = slot[0].take()
                && let Some(entry) = entry(&item)
                && seen.insert(entry.id.clone())
            {
                entries.push(entry);
            }
        }
        Ok(entries)
    }
}

fn entry(item: &IShellItem) -> Option<Entry> {
    let name = display(item, SIGDN_NORMALDISPLAY)?;
    let id = display(item, SIGDN_PARENTRELATIVEPARSING)?;
    if uninstaller(&name) {
        return None;
    }
    let target = target(item);
    let candidate = target.as_deref().unwrap_or(&id);
    if url(candidate) || document(candidate) || Path::new(candidate).is_dir() {
        return None;
    }
    let path = target.map(PathBuf::from).or_else(|| {
        let path = PathBuf::from(&id);
        path.is_file().then_some(path)
    });
    Some(Entry {
        id,
        name,
        kind: Kind::App,
        path,
        quick: Vec::new(),
    })
}

fn display(item: &IShellItem, how: SIGDN) -> Option<String> {
    // SAFETY: the shell string returned here is copied and freed by `com_string`.
    let text = unsafe { item.GetDisplayName(how) }.ok()?;
    com_string(text)
}

fn target(item: &IShellItem) -> Option<String> {
    let item = item.cast::<IShellItem2>().ok()?;
    // SAFETY: the shell string returned here is copied and freed by `com_string`.
    let target = unsafe { item.GetString(&LINK_TARGET) }.ok()?;
    com_string(target)
}

pub(super) fn com_string(text: PWSTR) -> Option<String> {
    if text.is_null() {
        return None;
    }
    // SAFETY: the shell hands back a NUL-terminated COM allocation, copied before it is freed.
    unsafe {
        let copied = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as _));
        copied.filter(|text| !text.trim().is_empty())
    }
}

fn uninstaller(name: &str) -> bool {
    let name = name.trim_start();
    let Some(prefix) = name.get(..9) else {
        return false;
    };
    prefix.eq_ignore_ascii_case("uninstall")
        && name[9..]
            .chars()
            .next()
            .is_none_or(|rest| rest.is_whitespace())
}

fn url(target: &str) -> bool {
    let Some((scheme, _)) = target.split_once(':') else {
        return false;
    };
    scheme.len() > 1
        && scheme
            .chars()
            .enumerate()
            .all(|(at, c)| c.is_ascii_alphanumeric() || (at > 0 && matches!(c, '+' | '-' | '.')))
}

fn document(target: &str) -> bool {
    Path::new(target).extension().is_some_and(|extension| {
        ["chm", "txt", "url", "htm", "html", "pdf"]
            .iter()
            .any(|doc| extension.eq_ignore_ascii_case(doc))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstallers_are_matched_by_their_first_word() {
        assert!(uninstaller("Uninstall breve"));
        assert!(uninstaller("  uninstall breve"));
        assert!(uninstaller("Uninstall"));
        assert!(!uninstaller("Uninstaller"));
        assert!(!uninstaller("breve uninstall"));
    }

    #[test]
    fn urls_have_a_scheme_but_drive_paths_do_not() {
        assert!(url("https://example.com"));
        assert!(url("microsoft-edge:https://example.com"));
        assert!(!url(r"C:\Program Files\breve\breve.exe"));
        assert!(!url(r"\\server\share\breve.exe"));
    }

    #[test]
    fn documentation_extensions_are_skipped() {
        assert!(document(r"C:\docs\readme.txt"));
        assert!(document(r"C:\docs\help.CHM"));
        assert!(document(r"C:\docs\release-notes.html"));
        assert!(!document(r"C:\Program Files\breve\breve.exe"));
    }
    #[test]
    #[ignore = "enumerates the real Start menu"]
    fn print_installed_apps() {
        let started = std::time::Instant::now();
        let entries = installed();
        println!("count={} elapsed={:?}", entries.len(), started.elapsed());
        for entry in entries.iter().take(10) {
            println!(
                "{} | id={} | path={}",
                entry.name,
                entry.id,
                entry
                    .path
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_default()
            );
        }
    }
}
