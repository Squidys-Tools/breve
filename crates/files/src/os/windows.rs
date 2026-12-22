use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_FILES, HANDLE};
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, BusType1394, BusTypeFileBackedVirtual, BusTypeSd, BusTypeUnknown,
    BusTypeUsb, BusTypeiScsi, CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_BOTH_DIR_INFO,
    FILE_LIST_DIRECTORY, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FileIdBothDirectoryInfo, FileIdBothDirectoryRestartInfo, GetDriveTypeW, GetFileAttributesExW,
    GetFileExInfoStandard, GetFileInformationByHandle, GetFileInformationByHandleEx,
    GetLogicalDrives, OPEN_EXISTING, STORAGE_BUS_TYPE, WIN32_FILE_ATTRIBUTE_DATA,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{
    IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_DEVICE_DESCRIPTOR,
    STORAGE_PROPERTY_QUERY, StorageDeviceProperty,
};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST,
};
use windows::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOTE, DRIVE_REMOVABLE};
use windows::core::{HSTRING, PCWSTR};

use super::{Item, Listing, settled};

pub const SEPARATOR: u8 = b'\\';
/// 1970 in the hundred-nanosecond ticks since 1601 that Windows counts in.
const UNIX_EPOCH: i64 = 116_444_736_000_000_000;
const TICKS: i64 = 10_000_000;
/// A link of any kind (`IsReparseTagNameSurrogate`): a OneDrive folder is a reparse point too, and
/// isn't one of these.
const NAME_SURROGATE: u32 = 0x2000_0000;

thread_local! {
    /// For the folder's entries, as u64s: they are aligned to eight bytes.
    static BUFFER: std::cell::RefCell<Vec<u64>> = std::cell::RefCell::new(vec![0; 16 * 1024]);
}

/// A handle closed when it goes.
pub(super) struct Open(pub HANDLE);

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: opened by whoever made this, and closed nowhere else.
        unsafe { CloseHandle(self.0) }.ok();
    }
}

pub fn path_of(bytes: Vec<u8>) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn join(folder: &Path, name: &[u8]) -> PathBuf {
    folder.join(String::from_utf8_lossy(name).as_ref())
}

/// The drives someone may have files on, each by its root.
pub fn drives() -> Vec<PathBuf> {
    // SAFETY: takes nothing, and gives a bit for each letter.
    let letters = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|at| letters >> at & 1 == 1)
        .map(|at| format!("{}:\\", char::from(b'A' + at)))
        .filter(|root| {
            let wide = HSTRING::from(root.as_str());
            // SAFETY: a string ending in a zero.
            let kind = unsafe { GetDriveTypeW(&wide) };
            [DRIVE_FIXED, DRIVE_REMOVABLE, DRIVE_REMOTE].contains(&kind)
        })
        .map(PathBuf::from)
        .collect()
}

/// The path as Windows' calls take it, told that it may be longer than 260 letters.
pub(super) fn wide(path: &Path) -> Vec<u16> {
    let text = path.as_os_str();
    let mut wide: Vec<u16> = Vec::with_capacity(text.len() + 8);
    let bytes = text.as_encoded_bytes();
    let rest: Vec<u16> = if bytes.get(1) == Some(&b':') {
        wide.extend(r"\\?\".encode_utf16());
        text.encode_wide().collect()
    } else if bytes.starts_with(br"\\") && !bytes.starts_with(br"\\?") {
        wide.extend(r"\\?\UNC\".encode_utf16());
        text.encode_wide().skip(2).collect()
    } else {
        text.encode_wide().collect()
    };
    wide.extend(rest);
    wide.push(0);
    wide
}

/// What is in `folder`, into `listing`. A link counts as a file, and is not followed.
pub fn list(folder: &Path, listing: &mut Listing) -> io::Result<()> {
    listing.clear();
    let path = wide(folder);
    // SAFETY: a path ending in a zero.
    let directory = Open(unsafe {
        CreateFileW(
            PCWSTR(path.as_ptr()),
            FILE_LIST_DIRECTORY.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    }?);
    let mut about = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: an open handle and a buffer of the right type. Read before the entries: a change
    // while they are read makes the folder look changed later.
    unsafe { GetFileInformationByHandle(directory.0, &mut about) }?;
    listing.stamp = settle(ticks(about.ftLastWriteTime));
    listing.number = u64::from(about.nFileIndexHigh) << 32 | u64::from(about.nFileIndexLow);
    BUFFER.with_borrow_mut(|buffer| read(&directory, buffer, listing))
}

fn read(directory: &Open, buffer: &mut [u64], listing: &mut Listing) -> io::Result<()> {
    let mut class = FileIdBothDirectoryRestartInfo;
    loop {
        let size = size_of_val(buffer) as u32;
        // SAFETY: an open handle, and a buffer as long as said.
        let result = unsafe {
            GetFileInformationByHandleEx(directory.0, class, buffer.as_mut_ptr().cast(), size)
        };
        class = FileIdBothDirectoryInfo;
        match result {
            Err(err) if err.code() == ERROR_NO_MORE_FILES.to_hresult() => return Ok(()),
            result => result?,
        }
        let mut at = 0;
        loop {
            // SAFETY: Windows filled the buffer with such records, aligned to eight bytes, each
            // saying how far on the next is; the name is as long as the record says.
            let (record, name) = unsafe {
                let record = buffer.as_ptr().byte_add(at).cast::<FILE_ID_BOTH_DIR_INFO>();
                let name = std::ptr::addr_of!((*record).FileName).cast::<u16>();
                let length = (*record).FileNameLength as usize / 2;
                (&*record, std::slice::from_raw_parts(name, length))
            };
            push(listing, record, name);
            if record.NextEntryOffset == 0 {
                break;
            }
            at += record.NextEntryOffset as usize;
        }
    }
}

fn push(listing: &mut Listing, record: &FILE_ID_BOTH_DIR_INFO, name: &[u16]) {
    // A name that isn't Unicode couldn't be opened by the path made of it.
    let name = std::ffi::OsString::from_wide(name);
    let Some(name) = name.to_str().filter(|name| *name != "." && *name != "..") else {
        return;
    };
    let has = |attribute: u32| record.FileAttributes & attribute != 0;
    // For a reparse point, this field holds what kind it is instead.
    let link = has(FILE_ATTRIBUTE_REPARSE_POINT.0) && record.EaSize & NAME_SURROGATE != 0;
    let folder = has(FILE_ATTRIBUTE_DIRECTORY.0) && !link;
    let seconds = (record.LastWriteTime - UNIX_EPOCH) / TICKS;
    listing.push(
        name.as_bytes(),
        Item {
            folder,
            hidden: has(FILE_ATTRIBUTE_HIDDEN.0) || name.starts_with('.'),
            modified: match folder {
                true => 0,
                false => seconds.clamp(0, i64::from(u32::MAX)) as u32,
            },
            ..Item::default()
        },
    );
}

fn ticks(time: windows::Win32::Foundation::FILETIME) -> i64 {
    i64::from(time.dwHighDateTime) << 32 | i64::from(time.dwLowDateTime)
}

fn settle(stamp: i64) -> i64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let modified = Duration::from_nanos((stamp - UNIX_EPOCH).max(0) as u64 * 100);
    settled(stamp, now.saturating_sub(modified))
}

/// The folder's stamp, to compare with the one it was listed with.
pub fn stamp(folder: &Path) -> io::Result<i64> {
    let path = wide(folder);
    let mut about = WIN32_FILE_ATTRIBUTE_DATA::default();
    let into = std::ptr::from_mut(&mut about).cast();
    // SAFETY: a path ending in a zero, and a buffer of the type the level asks for.
    unsafe { GetFileAttributesExW(PCWSTR(path.as_ptr()), GetFileExInfoStandard, into) }?;
    Ok(settle(ticks(about.ftLastWriteTime)))
}

/// Those in the computer: not on a USB port, in a card reader or on a server, nor an image.
pub fn built_in_drives() -> Vec<PathBuf> {
    (drives().into_iter())
        .filter(|root| {
            let root = HSTRING::from(root.as_path());
            // SAFETY: a string ending in a zero.
            unsafe { GetDriveTypeW(&root) == DRIVE_FIXED }
        })
        .filter(|root| bus_of(root).is_some_and(is_inside))
        .collect()
}

fn is_inside(bus: STORAGE_BUS_TYPE) -> bool {
    const OUTSIDE: [STORAGE_BUS_TYPE; 6] = [
        BusTypeUnknown,
        BusType1394,
        BusTypeUsb,
        BusTypeSd,
        BusTypeiScsi,
        BusTypeFileBackedVirtual,
    ];
    !OUTSIDE.contains(&bus)
}

/// What the drive is connected by. Asking wakes no drive that sleeps: Windows remembers.
fn bus_of(root: &Path) -> Option<STORAGE_BUS_TYPE> {
    let letter = root.to_str()?.trim_end_matches('\\');
    let volume = HSTRING::from(format!(r"\\.\{letter}"));
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    // The vendor's and the model's names follow what the type has.
    let mut about = [STORAGE_DEVICE_DESCRIPTOR::default(); 32];
    // SAFETY: a string ending in a zero, and buffers as long as said. Without asking for any access,
    // any user may open the drive.
    unsafe {
        let volume = Open(
            CreateFileW(
                &volume,
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                Default::default(),
                None,
            )
            .ok()?,
        );
        DeviceIoControl(
            volume.0,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some(std::ptr::from_ref(&query).cast()),
            size_of_val(&query) as u32,
            Some(about.as_mut_ptr().cast()),
            size_of_val(&about) as u32,
            None,
            None,
        )
        .ok()?;
    }
    Some(about[0].BusType)
}

/// Where Windows keeps a copy of each version of its own files.
pub fn stores() -> Vec<PathBuf> {
    let windows = std::env::var_os("SystemRoot").map(PathBuf::from);
    (windows.into_iter())
        .map(|windows| windows.join("WinSxS"))
        .collect()
}

pub fn is_hidden(folder: &Path) -> bool {
    let name = folder.file_name().unwrap_or_default();
    name.as_encoded_bytes().starts_with(b".")
        || std::fs::symlink_metadata(folder)
            .is_ok_and(|about| about.file_attributes() & FILE_ATTRIBUTE_HIDDEN.0 != 0)
}

/// Drives mounted in a folder are links here, which are never followed.
pub fn other_drives() -> Vec<PathBuf> {
    Vec::new()
}

/// The heap gives back large blocks by itself.
pub fn free_unused() {}

/// Let everything else on the machine go first, for the rest of this thread.
pub fn lower_priority() {
    // SAFETY: the current thread; a refusal only leaves it as it was.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) }.ok();
}
