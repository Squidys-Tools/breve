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
    (mounts().into_iter())
        .map(|mount| mount.path)
        .filter(|path| path != Path::new("/"))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Disk,
    Server,
    /// The kernel's own, or an app's image.
    System,
}

#[derive(Debug, PartialEq, Eq)]
struct Mount {
    path: PathBuf,
    source: Source,
    device: PathBuf,
}

fn mounts() -> Vec<Mount> {
    let mounts = std::fs::read("/proc/self/mountinfo").unwrap_or_default();
    (mounts.split(|&byte| byte == b'\n'))
        .filter_map(mount)
        .collect()
}

fn mount(line: &[u8]) -> Option<Mount> {
    const SERVERS: [&[u8]; 6] = [
        b"nfs",
        b"nfs4",
        b"cifs",
        b"smb3",
        b"fuse.sshfs",
        b"fuse.rclone",
    ];
    let mut fields = line.split(|&byte| byte == b' ');
    let path = path_of(unescape(fields.nth(4)?));
    let mut fields = fields.skip_while(|field| *field != b"-").skip(1);
    let (kind, device) = (fields.next()?, fields.next()?);
    // Snap mounts each app from an image of its own.
    let is_disk = (device.starts_with(b"/dev/") || kind == b"zfs") && kind != b"squashfs";
    let source = match SERVERS.contains(&kind) {
        true => Source::Server,
        false if is_disk => Source::Disk,
        false => Source::System,
    };
    Some(Mount {
        path,
        source,
        device: path_of(unescape(device)),
    })
}

/// The drives someone may have files on: the system's own first, then those mounted in it, less
/// the ones it keeps for itself.
pub fn drives() -> Vec<PathBuf> {
    let mut drives: Vec<PathBuf> = (other_places().into_iter())
        .map(|mount| mount.path)
        .chain([PathBuf::from("/")])
        .collect();
    drives.sort();
    drives.dedup();
    drives
}

/// What is mounted in the system's own drive that someone may have files on.
fn other_places() -> Vec<Mount> {
    const SYSTEM: [&str; 7] = ["/boot", "/efi", "/etc", "/nix", "/snap", "/usr", "/var"];
    (mounts().into_iter())
        .filter(|mount| match mount.source {
            // Single files can be mounted as well.
            Source::Disk => mount.path.is_dir(),
            // One that is away would hang whoever asks it anything.
            Source::Server => true,
            Source::System => false,
        })
        .filter(|mount| !SYSTEM.iter().any(|own| mount.path.starts_with(own)))
        // The home folder is offered by itself, with whatever it is on.
        .filter(|mount| !holds_home(&mount.path))
        .collect()
}

fn holds_home(folder: &Path) -> bool {
    std::env::var_os("HOME").is_some_and(|home| Path::new(&home).starts_with(folder))
}

/// Those in the computer: not on a USB port, in a card reader or on a server, nor an image.
pub fn built_in_drives() -> Vec<PathBuf> {
    // A drive can be mounted in several places, such as one for each snapshot of it.
    let mut devices: Vec<PathBuf> = (mounts().into_iter())
        .filter(|mount| holds_home(&mount.path) || mount.path == Path::new("/"))
        .map(|mount| mount.device)
        .collect();
    let mut drives = vec![PathBuf::from("/")];
    for mount in other_places() {
        if mount.source == Source::Disk
            && !mount
                .path
                .iter()
                .any(|name| name.as_bytes().starts_with(b"."))
            && !devices.contains(&mount.device)
            && let Ok(device) = mount.device.canonicalize()
            && let Some(name) = device.file_name()
            && is_inside(Path::new("/sys"), name)
        {
            devices.push(mount.device);
            drives.push(mount.path);
        }
    }
    drives
}

/// Whether the block device `name` is part of the computer, as `sys` tells.
fn is_inside(sys: &Path, name: &OsStr) -> bool {
    let Ok(at) = sys.join("class/block").join(name).canonicalize() else {
        return false;
    };
    // An encrypted drive or several joined into one stand for those below them.
    if at.iter().any(|part| part == "virtual") {
        let below = std::fs::read_dir(at.join("slaves"));
        let mut below = below.into_iter().flatten().flatten().peekable();
        return below.peek().is_some() && below.all(|below| is_inside(sys, &below.file_name()));
    }
    let disk = match at.join("partition").exists() {
        true => at.parent().unwrap_or(&at),
        false => &at,
    };
    let says = |file: &str, what: &str| {
        std::fs::read_to_string(disk.join(file)).is_ok_and(|text| text.trim() == what)
    };
    let is_outside = |part: &OsStr| {
        let part = part.as_bytes();
        // What follows is the port's number, or an iSCSI connection's.
        part.starts_with(b"usb") || part.starts_with(b"session")
    };
    !at.iter().any(is_outside) && !says("removable", "1") && !says("device/type", "SD")
}

/// Where package managers keep their copies of everything, by the million.
pub fn stores() -> Vec<PathBuf> {
    [
        "/nix/store",
        "/gnu/store",
        "/var/lib/flatpak",
        "/var/lib/docker",
    ]
    .map(PathBuf::from)
    .to_vec()
}

pub fn is_hidden(folder: &Path) -> bool {
    let name = folder.file_name().unwrap_or_default();
    name.as_bytes().starts_with(b".")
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

/// Hand back the memory a build took: glibc keeps what its threads freed for good, which here is
/// some hundred megabytes.
pub fn free_unused() {
    #[cfg(target_env = "gnu")]
    // SAFETY: only frees what nothing uses.
    unsafe {
        libc::malloc_trim(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disk_is_told_from_the_systems_own_mounts() {
        let read = |line: &str| {
            let mount = mount(line.as_bytes()).unwrap();
            (mount.path, mount.source)
        };
        let disk = "36 35 98:0 / /mnt/data rw,noatime master:1 - ext4 /dev/sdb1 rw";
        assert_eq!(read(disk), (PathBuf::from("/mnt/data"), Source::Disk));
        let share = "40 35 0:50 / /mnt/nas rw - cifs //nas/share rw";
        assert_eq!(read(share), (PathBuf::from("/mnt/nas"), Source::Server));
        assert_eq!(
            read("22 35 0:20 / /proc rw shared:5 - proc proc rw").1,
            Source::System
        );
        assert_eq!(
            read("50 35 7:0 / /snap/core/1 ro shared:9 - squashfs /dev/loop0 ro").1,
            Source::System
        );
        assert_eq!(mount(b""), None);
    }

    #[test]
    fn a_drive_in_the_computer_is_told_from_one_plugged_in() {
        let sys = std::env::temp_dir().join(format!("breve-files-sys-{}", std::process::id()));
        let device = |at: &str, files: &[(&str, &str)]| {
            let at = sys.join("devices").join(at);
            std::fs::create_dir_all(at.join("slaves")).unwrap();
            for (file, says) in files {
                std::fs::create_dir_all(at.join(file).parent().unwrap()).unwrap();
                std::fs::write(at.join(file), says).unwrap();
            }
            let class = sys.join("class/block");
            std::fs::create_dir_all(&class).unwrap();
            std::os::unix::fs::symlink(&at, class.join(at.file_name().unwrap())).unwrap();
        };
        device("pci0/nvme0n1", &[("removable", "0\n")]);
        device("pci0/nvme0n1/nvme0n1p2", &[("partition", "2\n")]);
        device("pci0/usb2/2-1/sdb", &[("removable", "0\n")]);
        device("pci0/usb2/2-1/sdb/sdb1", &[("partition", "1\n")]);
        device("pci0/ata1/sr0", &[("removable", "1\n")]);
        device("pci0/mmc0/mmcblk0", &[("device/type", "SD\n")]);
        device("virtual/dm-0", &[("slaves/nvme0n1p2", "")]);
        device("virtual/dm-1", &[("slaves/sdb1", "")]);
        device("virtual/loop0", &[]);
        let inside = |name: &str| is_inside(&sys, OsStr::new(name));
        for (name, expected) in [
            ("nvme0n1p2", true),
            ("sdb1", false),
            ("sr0", false),
            ("mmcblk0", false),
            ("dm-0", true),
            ("dm-1", false),
            ("loop0", false),
            ("gone", false),
        ] {
            assert_eq!(inside(name), expected, "{name}");
        }
        std::fs::remove_dir_all(&sys).unwrap();
    }

    #[test]
    fn a_mount_point_with_a_space_is_read_back() {
        assert_eq!(unescape(br"/media/me/My\040Disk"), b"/media/me/My Disk");
        assert_eq!(unescape(br"/a\134b\"), br"/a\b\");
    }
}
