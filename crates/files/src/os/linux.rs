use std::ffi::{CString, OsStr};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::{Item, Listing, settled};

pub const SEPARATOR: u8 = b'/';
const NANOS: i64 = 1_000_000_000;

thread_local! {
    /// For `getdents64`, as u64s: its records are aligned to eight bytes.
    static BUFFER: std::cell::RefCell<Vec<u64>> = std::cell::RefCell::new(vec![0; 16 * 1024]);
}

pub fn path_of(bytes: Vec<u8>) -> PathBuf {
    PathBuf::from(std::ffi::OsString::from_vec(bytes))
}

pub fn join(folder: &Path, name: &[u8]) -> PathBuf {
    folder.join(OsStr::from_bytes(name))
}

fn c_path(path: &Path) -> io::Result<CString> {
    CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other)
}

/// What is in `folder`, into `listing`. A link counts as a file, and is not followed.
pub fn list(folder: &Path, listing: &mut Listing) -> io::Result<()> {
    listing.clear();
    let path = c_path(folder)?;
    let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
    // SAFETY: a path ending in a zero byte.
    let descriptor = unsafe { libc::open(path.as_ptr(), flags) };
    if descriptor < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: just opened, and owned by nobody else.
    let directory = unsafe { OwnedFd::from_raw_fd(descriptor) };
    // Read before the entries: a change while they are read makes the folder look changed later.
    let status = status(directory.as_raw_fd(), c"", libc::AT_EMPTY_PATH)?;
    listing.stamp = stamp_of(&status);
    listing.number = status.stx_ino;
    BUFFER.with_borrow_mut(|buffer| read(&directory, buffer, listing))
}

fn read(directory: &OwnedFd, buffer: &mut [u64], listing: &mut Listing) -> io::Result<()> {
    /// Before the name in a `linux_dirent64`: inode, offset, record length and type.
    const NAME: usize = 19;
    loop {
        // SAFETY: the buffer is as long as said.
        let got = unsafe {
            libc::syscall(
                libc::SYS_getdents64,
                directory.as_raw_fd(),
                buffer.as_mut_ptr(),
                size_of_val(buffer),
            )
        };
        if got < 0 {
            return Err(io::Error::last_os_error());
        }
        if got == 0 {
            return Ok(());
        }
        let mut records = &bytemuck::cast_slice::<u64, u8>(buffer)[..got as usize];
        while records.len() > NAME {
            let length = usize::from(u16::from_le_bytes([records[16], records[17]]));
            let (record, rest) = records.split_at(length.clamp(NAME + 1, records.len()));
            records = rest;
            let Ok(name) = std::ffi::CStr::from_bytes_until_nul(&record[NAME..]) else {
                continue;
            };
            let bytes = name.to_bytes();
            if bytes == b"." || bytes == b".." {
                continue;
            }
            let mut item = Item {
                folder: record[18] == libc::DT_DIR,
                hidden: bytes.first() == Some(&b'.'),
                ..Item::default()
            };
            if !item.folder
                && let Ok(status) = status(directory.as_raw_fd(), name, libc::AT_SYMLINK_NOFOLLOW)
            {
                // Some file systems don't say in the record what it is.
                item.folder = u32::from(status.stx_mode) & libc::S_IFMT == libc::S_IFDIR;
                if !item.folder {
                    item.modified = status.stx_mtime.tv_sec.clamp(0, i64::from(u32::MAX)) as u32;
                }
            }
            listing.push(bytes, item);
        }
    }
}

fn status(directory: i32, name: &std::ffi::CStr, flags: i32) -> io::Result<libc::statx> {
    // SAFETY: plain numbers, for which zeros are fine.
    let mut status: libc::statx = unsafe { std::mem::zeroed() };
    let wanted = libc::STATX_TYPE | libc::STATX_MTIME | libc::STATX_INO;
    // What the machine already knows is enough: no asking a server.
    let flags = flags | libc::AT_STATX_DONT_SYNC | libc::AT_NO_AUTOMOUNT;
    // SAFETY: a name ending in a zero byte, and a buffer of the right type.
    let result = unsafe { libc::statx(directory, name.as_ptr(), flags, wanted, &mut status) };
    match result {
        0 => Ok(status),
        _ => Err(io::Error::last_os_error()),
    }
}

fn stamp_of(status: &libc::statx) -> i64 {
    let time = &status.stx_mtime;
    let stamp = time.tv_sec.saturating_mul(NANOS) + i64::from(time.tv_nsec);
    let modified = UNIX_EPOCH + Duration::from_nanos(stamp.max(0) as u64);
    let age = SystemTime::now().duration_since(modified);
    settled(stamp, age.unwrap_or_default())
}

/// The folder's stamp, to compare with the one it was listed with.
pub fn stamp(folder: &Path) -> io::Result<i64> {
    let path = c_path(folder)?;
    Ok(stamp_of(&status(
        libc::AT_FDCWD,
        &path,
        libc::AT_SYMLINK_NOFOLLOW,
    )?))
}

/// Other file systems mounted somewhere in this one: `/proc`, a USB stick, a network share. Each is
/// indexed only when chosen itself.
pub fn other_drives() -> Vec<PathBuf> {
    let mounts = std::fs::read("/proc/self/mountinfo").unwrap_or_default();
    (mounts.split(|&byte| byte == b'\n'))
        .filter_map(|line| line.split(|&byte| byte == b' ').nth(4))
        .map(|path| path_of(unescape(path)))
        .filter(|path| path != Path::new("/"))
        .collect()
}

/// The kernel writes a space in a path as `\040`, and a few more like it.
fn unescape(path: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(path.len());
    let mut rest = path;
    while let Some((&byte, after)) = rest.split_first() {
        rest = after;
        let digits = after
            .get(..3)
            .and_then(|digits| std::str::from_utf8(digits).ok());
        if byte == b'\\'
            && let Some(code) = digits.and_then(|digits| u8::from_str_radix(digits, 8).ok())
        {
            out.push(code);
            rest = &after[3..];
        } else {
            out.push(byte);
        }
    }
    out
}

/// Let everything else on the machine go first, for the rest of this thread.
pub fn lower_priority() {
    /// The best-effort class at its lowest, from `linux/ioprio.h`.
    const LOWEST_IO: libc::c_int = 2 << 13 | 7;
    const THIS_THREAD: libc::c_int = 0;
    const WHO_PROCESS: libc::c_int = 1;
    // SAFETY: plain numbers; a refusal only leaves the thread as it was.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 10);
        libc::syscall(libc::SYS_ioprio_set, WHO_PROCESS, THIS_THREAD, LOWEST_IO);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mount_point_with_a_space_is_read_back() {
        assert_eq!(unescape(br"/media/me/My\040Disk"), b"/media/me/My Disk");
        assert_eq!(unescape(br"/a\134b\"), br"/a\b\");
    }
}
