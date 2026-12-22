//! NTFS keeps a journal of every change on a drive. Reading it from where the index left off tells
//! which folders changed, without looking at any of them. Any user may read it this way; the
//! records then carry no names, only the numbers of the file and of the folder it is in.

use std::collections::HashMap;
use std::io;
use std::path::{Component, Path, PathBuf, Prefix};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, GetVolumeInformationW, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{
    FSCTL_QUERY_USN_JOURNAL, FSCTL_READ_UNPRIVILEGED_USN_JOURNAL, READ_USN_JOURNAL_DATA_V0,
    USN_JOURNAL_DATA_V0, USN_REASON_FILE_CREATE, USN_REASON_FILE_DELETE,
    USN_REASON_RENAME_NEW_NAME, USN_REASON_RENAME_OLD_NAME, USN_RECORD_V2,
};
use windows::core::{HSTRING, PCWSTR};

use super::system::{Open, wide};
use crate::index::Index;
use crate::library::Place;
use crate::tree::NO_PARENT;

/// The changes that make a folder's list of names another. A file written to is not one: its date
/// is read again with its folder.
const REASONS: u32 = USN_REASON_FILE_CREATE
    | USN_REASON_FILE_DELETE
    | USN_REASON_RENAME_NEW_NAME
    | USN_REASON_RENAME_OLD_NAME;

/// The drive a path is on, `C:\`; None on a network share.
fn drive(path: &Path) -> Option<String> {
    match path.components().next()? {
        Component::Prefix(prefix) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                Some(format!(r"{}:\", char::from(letter).to_ascii_uppercase()))
            }
            Prefix::Verbatim(_)
            | Prefix::VerbatimUNC(_, _)
            | Prefix::DeviceNS(_)
            | Prefix::UNC(_, _) => None,
        },
        Component::RootDir | Component::CurDir | Component::ParentDir | Component::Normal(_) => {
            None
        }
    }
}

fn open(drive: &str) -> io::Result<Open> {
    let path = wide(Path::new(drive));
    // SAFETY: a path ending in a zero.
    let handle: HANDLE = unsafe {
        CreateFileW(
            PCWSTR(path.as_ptr()),
            FILE_READ_ATTRIBUTES.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    }?;
    Ok(Open(handle))
}

fn place(drive: &str) -> io::Result<Place> {
    let volume = open(drive)?;
    let mut about = USN_JOURNAL_DATA_V0::default();
    // SAFETY: an open handle, and a buffer of the type this call fills.
    unsafe {
        DeviceIoControl(
            volume.0,
            FSCTL_QUERY_USN_JOURNAL,
            None,
            0,
            Some(std::ptr::from_mut(&mut about).cast()),
            size_of_val(&about) as u32,
            Some(&mut 0),
            None,
        )
    }?;
    Ok(Place {
        drive: drive.to_owned(),
        journal: about.UsnJournalID,
        next: about.NextUsn,
    })
}

/// Where the journals of the drives these folders are on are now, for those that keep one.
pub(crate) fn places(roots: &[PathBuf]) -> Vec<Place> {
    let mut drives: Vec<String> = roots.iter().filter_map(|root| drive(root)).collect();
    drives.sort();
    drives.dedup();
    drives
        .iter()
        .filter_map(|drive| place(drive).ok())
        .collect()
}

/// The numbers of the folders that changed from `from` to `to`, sorted. An error where the journal
/// no longer goes back that far.
fn read(from: &Place, to: &Place) -> io::Result<Vec<u64>> {
    if from.journal != to.journal {
        return Err(io::Error::other("the drive's journal was made anew"));
    }
    let volume = open(&from.drive)?;
    let mut folders = Vec::new();
    let mut buffer = vec![0u64; 32 * 1024];
    let mut next = from.next;
    while next < to.next {
        let ask = READ_USN_JOURNAL_DATA_V0 {
            StartUsn: next,
            ReasonMask: REASONS,
            UsnJournalID: from.journal,
            ..Default::default()
        };
        let mut got = 0;
        // SAFETY: an open handle, and buffers as long as said.
        unsafe {
            DeviceIoControl(
                volume.0,
                FSCTL_READ_UNPRIVILEGED_USN_JOURNAL,
                Some(std::ptr::from_ref(&ask).cast()),
                size_of_val(&ask) as u32,
                Some(buffer.as_mut_ptr().cast()),
                size_of_val(&buffer[..]) as u32,
                Some(&mut got),
                None,
            )
        }?;
        let bytes = &bytemuck::cast_slice::<u64, u8>(&buffer)[..got as usize];
        // First where to go on from, then the records.
        let Some((after, records)) = bytes.split_first_chunk() else {
            break;
        };
        let after = i64::from_le_bytes(*after);
        changed_folders(records, &mut folders);
        if after <= next {
            break;
        }
        next = after;
    }
    folders.sort_unstable();
    folders.dedup();
    Ok(folders)
}

fn changed_folders(mut records: &[u8], folders: &mut Vec<u64>) {
    const PARENT: usize = std::mem::offset_of!(USN_RECORD_V2, ParentFileReferenceNumber);
    while let Some(length) = records
        .first_chunk()
        .map(|length| u32::from_le_bytes(*length))
    {
        let version = records.get(4..6);
        if version == Some(&2u16.to_le_bytes())
            && let Some(parent) = records.get(PARENT..PARENT + 8)
            && let Ok(parent) = parent.try_into()
        {
            folders.push(u64::from_le_bytes(parent));
        }
        match records.get(length as usize..) {
            Some(rest) if length > 0 => records = rest,
            _ => return,
        }
    }
}

/// How the changed folders of a drive are told.
#[derive(Clone, Copy)]
enum Told<'a> {
    /// Its journal's, by their numbers.
    ByJournal(&'a [u64]),
    /// Their stamps have moved.
    ByStamp,
    /// Not at all: any of them may have.
    Never,
}

/// Whether adding a file to a folder there leaves the folder's stamp as it was: so it is on the FAT
/// file systems, exFAT among them.
fn is_fat(drive: &str) -> bool {
    let mut name = [0; 16];
    let drive = HSTRING::from(drive);
    // SAFETY: a string ending in a zero, and a buffer as long as said.
    let known = unsafe { GetVolumeInformationW(&drive, None, None, None, None, Some(&mut name)) };
    known.is_ok()
        && String::from_utf16_lossy(&name)
            .to_ascii_uppercase()
            .contains("FAT")
}

/// The folders to read again: what the journals say since `since`, and for what is on a drive
/// without one, what `compare` finds. With them, the places reached.
pub(crate) fn dirty(
    index: &Index,
    folders: &[(u32, i64)],
    since: &[Place],
    now: Vec<Place>,
    compare: impl FnOnce(&[(u32, i64)]) -> Vec<u32>,
) -> (Vec<u32>, Vec<Place>) {
    let read: HashMap<&str, Vec<u64>> = (now.iter())
        .filter_map(|to| {
            let from = since.iter().find(|from| from.drive == to.drive)?;
            Some((to.drive.as_str(), read(from, to).ok()?))
        })
        .collect();
    let mut dirty = Vec::new();
    let mut rest = Vec::new();
    // By the root they are under. The folders come a root at a time, but for those added since the
    // index was built.
    let mut roots: HashMap<u32, Told> = HashMap::new();
    for &(folder, stamp) in folders {
        let mut root = folder;
        while index.parent(root) != NO_PARENT {
            root = index.parent(root);
        }
        let told = roots.entry(root).or_insert_with(|| {
            let path = super::path_of(index.folder_name(root).to_vec());
            let Some(drive) = drive(&path) else {
                return Told::ByStamp;
            };
            match read.get(drive.as_str()) {
                Some(changes) => Told::ByJournal(changes),
                None if is_fat(&drive) => Told::Never,
                None => Told::ByStamp,
            }
        });
        match told {
            Told::ByJournal(changes) => {
                if changes.binary_search(&index.number(folder)).is_ok() {
                    dirty.push(folder);
                }
            }
            Told::ByStamp => rest.push((folder, stamp)),
            Told::Never => dirty.push(folder),
        }
    }
    if !rest.is_empty() {
        dirty.extend(compare(&rest));
        dirty.sort_unstable();
    }
    (dirty, now)
}
