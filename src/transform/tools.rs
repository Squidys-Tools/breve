//! The mature tools Transform runs instead of reimplementing them (FFmpeg, ImageMagick, ...):
//! each is a pinned release archive, downloaded on first use (see `fetch`), unpacked under
//! `%LOCALAPPDATA%\breve\tools`, and run as a process of its own, without a window.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::fetch::{Pinned, Status, root};

use crate::log::{LogErr, MissingOk};
use crate::os::process::Background;

/// One downloadable tool: its archive, and the program inside it.
pub struct Tool {
    pub archive: Pinned,
    /// The folder it is unpacked into, under `tools`.
    pub dir: &'static str,
    /// The program (or library) to use, relative to the archive's root.
    pub program: &'static str,
}

impl Tool {
    fn home(&self) -> io::Result<PathBuf> {
        Ok(root()?.join("tools").join(self.dir))
    }

    /// Where the program is once the tool is here.
    pub fn program(&self) -> io::Result<PathBuf> {
        Ok(self.home()?.join(self.program))
    }

    pub fn status(&self) -> Status {
        match self.program() {
            Ok(p) if p.is_file() => Status::Ready,
            _ if self.archive.status() == Status::Downloading => Status::Downloading,
            _ => Status::Missing,
        }
    }

    /// The program, downloading and unpacking the tool first if it isn't here yet. Blocking.
    pub fn get(&self, progress: &dyn Fn(f32), cancel: &AtomicBool) -> io::Result<PathBuf> {
        self.get_with(&|_| true, progress, cancel)
    }

    /// As `get`, unpacking only the archive's files that `keep` takes (by their path in it).
    pub fn get_with(
        &self,
        keep: &dyn Fn(&Path) -> bool,
        progress: &dyn Fn(f32),
        cancel: &AtomicBool,
    ) -> io::Result<PathBuf> {
        let program = self.program()?;
        if program.is_file() {
            return Ok(program);
        }
        let archive = self.archive.download(progress, cancel)?;
        let home = self.home()?;
        // Unpacked beside its final place and renamed in, so a half-unpacked tool never counts.
        let staging = home.with_extension("unpacking");
        fs::remove_dir_all(&staging).missing_ok().log_err();
        let unpacked = unpack(&archive, &staging, keep, cancel);
        if let Err(err) = unpacked {
            fs::remove_dir_all(&staging).missing_ok().log_err();
            return Err(err);
        }
        fs::remove_dir_all(&home).missing_ok().log_err();
        fs::rename(&staging, &home)?;
        fs::remove_file(&archive).missing_ok().log_err();
        if !program.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("{} isn't where it should be", self.program),
            ));
        }
        Ok(program)
    }
}

/// Unpack the entries `keep` takes under `to`, by the archive's kind: `.zip`, `.tgz` or
/// `.tar.gz`, `.7z`, a single gzipped program, or an AppImage. Names that would land outside
/// `to` are skipped.
fn unpack(
    archive: &Path,
    to: &Path,
    keep: &dyn Fn(&Path) -> bool,
    cancel: &AtomicBool,
) -> io::Result<()> {
    let name = archive.to_string_lossy().to_ascii_lowercase();
    if name.ends_with(".tgz") || name.ends_with(".tar.gz") {
        untar_gz(archive, to, keep, cancel)
    } else if name.ends_with(".gz") {
        gunzip(archive, to)
    } else if name.ends_with(".appimage") {
        unpack_appimage(archive, to)
    } else if name.ends_with(".7z") {
        un7z(archive, to, keep, cancel)
    } else {
        unzip(archive, to, keep, cancel)
    }
}

/// `name` as a path under the archive's root, or `None` if it would escape it.
fn enclosed(name: &Path) -> Option<PathBuf> {
    use std::path::Component;
    let mut out = PathBuf::new();
    for part in name.components() {
        match part {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

fn write_entry(to: &Path, name: &Path, data: &mut dyn Read) -> io::Result<()> {
    let path = to.join(name);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    io::copy(data, &mut File::create(&path)?)?;
    Ok(())
}

fn untar_gz(
    archive: &Path,
    to: &Path,
    keep: &dyn Fn(&Path) -> bool,
    cancel: &AtomicBool,
) -> io::Result<()> {
    let gz = flate2::read::GzDecoder::new(BufReader::new(File::open(archive)?));
    let mut tar = tar::Archive::new(gz);
    for entry in tar.entries()? {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let mut entry = entry?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let Some(name) = enclosed(&entry.path()?) else {
            continue;
        };
        if keep(&name) {
            write_entry(to, &name, &mut entry)?;
            if entry.header().mode()? & 0o111 != 0 {
                executable(&to.join(&name))?;
            }
        }
    }
    Ok(())
}

/// One gzipped program, kept under `to` by the archive's name without `.gz`.
fn gunzip(archive: &Path, to: &Path) -> io::Result<()> {
    let stem = archive.file_stem().ok_or(io::ErrorKind::InvalidInput)?;
    let mut data = flate2::read::GzDecoder::new(BufReader::new(File::open(archive)?));
    write_entry(to, Path::new(stem), &mut data)?;
    executable(&to.join(stem))
}

/// An AppImage unpacks itself: `--appimage-extract` writes `squashfs-root` where it runs.
fn unpack_appimage(archive: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    let image = to.join("image.AppImage");
    fs::copy(archive, &image)?;
    executable(&image)?;
    let status = Command::new(&image)
        .arg("--appimage-extract")
        .current_dir(to)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    fs::remove_file(&image).missing_ok().log_err();
    if !status.success() {
        return Err(io::Error::other(format!(
            "the AppImage didn't unpack ({status})"
        )));
    }
    Ok(())
}

#[cfg(unix)]
fn executable(path: &Path) -> io::Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

/// Windows runs a program by its name, not a mode bit.
#[cfg(windows)]
fn executable(_path: &Path) -> io::Result<()> {
    Ok(())
}

fn un7z(
    archive: &Path,
    to: &Path,
    keep: &dyn Fn(&Path) -> bool,
    cancel: &AtomicBool,
) -> io::Result<()> {
    let mut reader = sevenz_rust2::ArchiveReader::open(archive, sevenz_rust2::Password::empty())
        .map_err(io::Error::other)?;
    reader
        .for_each_entries(|entry, data| {
            if cancel.load(Ordering::Relaxed) {
                return Err(io::Error::from(io::ErrorKind::Interrupted).into());
            }
            if entry.is_directory() || !entry.has_stream() {
                return Ok(true);
            }
            if let Some(name) = enclosed(Path::new(entry.name()))
                && keep(&name)
            {
                write_entry(to, &name, data)?;
            }
            Ok(true)
        })
        .map_err(|e| match e {
            sevenz_rust2::Error::Io(io, _) => io,
            other => io::Error::other(other),
        })
}

fn unzip(
    archive: &Path,
    to: &Path,
    keep: &dyn Fn(&Path) -> bool,
    cancel: &AtomicBool,
) -> io::Result<()> {
    let mut zip = zip::ZipArchive::new(File::open(archive)?).map_err(io::Error::other)?;
    for i in 0..zip.len() {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let mut entry = zip.by_index(i).map_err(io::Error::other)?;
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        if !entry.is_dir() && keep(&name) {
            write_entry(to, &name, &mut entry)?;
        }
    }
    Ok(())
}

/// Run `program` to the end, without a window and below normal priority, handing each line it
/// writes to stdout to `line` (FFmpeg's `-progress pipe:1` reports there). Setting `cancel`
/// ends the process. A failure carries the last thing it wrote to stderr.
pub fn run(
    program: &Path,
    args: &[&std::ffi::OsStr],
    cancel: &AtomicBool,
    line: &mut dyn FnMut(&str),
) -> io::Result<()> {
    run_with(program, args, cancel, &mut |stdout| {
        for text in BufReader::new(stdout).lines() {
            match text {
                Ok(text) => line(&text),
                Err(_) => break,
            }
        }
    })
}

/// Run `program` as `run` does and return everything it wrote to stdout, for a tool that
/// answers there (ffprobe's JSON, a decoded frame).
pub fn read(program: &Path, args: &[&std::ffi::OsStr], cancel: &AtomicBool) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    run_with(program, args, cancel, &mut |mut stdout| {
        stdout.read_to_end(&mut out).log_err();
    })?;
    Ok(out)
}

fn run_with(
    program: &Path,
    args: &[&std::ffi::OsStr],
    cancel: &AtomicBool,
    stdout_to: &mut dyn FnMut(std::process::ChildStdout),
) -> io::Result<()> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn_in_background()?;
    let (Some(stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(io::Error::other("the tool's output isn't piped"));
    };
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        stderr.read_to_string(&mut text).log_err();
        text
    });
    // The process may print nothing for a long while, so a watcher ends it on cancel rather
    // than the reader, which is blocked on its output. It only runs while a transform does.
    let watcher = std::thread::scope(|scope| {
        let watcher = scope.spawn(|| {
            loop {
                if let Some(status) = child.try_wait()? {
                    return Ok(status);
                }
                if cancel.load(Ordering::Relaxed) {
                    child.kill().log_err();
                    child.wait().log_err();
                    return Err(io::Error::from(io::ErrorKind::Interrupted));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        stdout_to(stdout);
        watcher
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("the cancel watcher panicked")))
    });
    let errors = errors.join().unwrap_or_default();
    let status = watcher?;
    if status.success() {
        return Ok(());
    }
    let name = program.file_stem().unwrap_or_default().to_string_lossy();
    crate::log(&format!("{name} failed ({status}): {errors}"));
    let last = errors.lines().rev().find(|l| !l.trim().is_empty());
    Err(io::Error::other(match last {
        Some(last) => format!("{name}: {}", last.trim()),
        None => format!("{name} stopped with {status}"),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_runs_without_a_window_and_reports_its_lines() {
        #[cfg(windows)]
        let (cmd, flag, name) = (Path::new(r"C:\Windows\System32\cmd.exe"), "/c", "cmd");
        #[cfg(unix)]
        let (cmd, flag, name) = (Path::new("/bin/sh"), "-c", "sh");
        let mut lines = Vec::new();
        let args = [flag, "echo one&& echo two"].map(std::ffi::OsStr::new);
        run(cmd, &args, &AtomicBool::new(false), &mut |l| {
            lines.push(l.trim().to_owned())
        })
        .unwrap();
        assert_eq!(lines, ["one", "two"]);

        let args = [flag, "echo broken 1>&2 && exit 3"].map(std::ffi::OsStr::new);
        let err = run(cmd, &args, &AtomicBool::new(false), &mut |_| {}).unwrap_err();
        assert_eq!(err.to_string(), format!("{name}: broken"));

        let args = [flag, "echo bytes"].map(std::ffi::OsStr::new);
        let out = read(cmd, &args, &AtomicBool::new(false)).unwrap();
        assert_eq!(out.trim_ascii(), b"bytes");
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("breve-tools-{}-{tag}", std::process::id()));
        fs::remove_dir_all(&dir).missing_ok().log_err();
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn tar_gz_unpacks_what_it_keeps_and_nothing_outside() {
        let dir = scratch("tgz");
        let archive = dir.join("t.tgz");
        let gz = flate2::write::GzEncoder::new(
            File::create(&archive).unwrap(),
            flate2::Compression::fast(),
        );
        let mut tar = tar::Builder::new(gz);
        for (name, body, mode) in [
            ("bin/pdfium.dll", &b"dll"[..], 0o644),
            ("bin/tool", b"run", 0o755),
            ("LICENSE", b"text", 0o644),
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_size(body.len() as u64);
            header.set_mode(mode);
            header.set_cksum();
            tar.append_data(&mut header, name, body).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap();
        let out = dir.join("out");
        let keep = |p: &Path| p.starts_with("bin");
        unpack(&archive, &out, &keep, &AtomicBool::new(false)).unwrap();
        assert_eq!(fs::read(out.join("bin/pdfium.dll")).unwrap(), b"dll");
        #[cfg(unix)]
        for (name, mode) in [("bin/pdfium.dll", 0o644), ("bin/tool", 0o755)] {
            let meta = fs::metadata(out.join(name)).unwrap();
            assert_eq!(meta.permissions().mode() & 0o777, mode, "{name}");
        }
        assert!(!out.join("LICENSE").exists());
        // A program gzipped alone keeps its name, runnable.
        let single = dir.join("ffmpeg-linux.gz");
        let mut gz = flate2::write::GzEncoder::new(
            File::create(&single).unwrap(),
            flate2::Compression::fast(),
        );
        std::io::Write::write_all(&mut gz, b"elf").unwrap();
        gz.finish().unwrap();
        unpack(&single, &out, &keep, &AtomicBool::new(false)).unwrap();
        assert_eq!(fs::read(out.join("ffmpeg-linux")).unwrap(), b"elf");
        assert_eq!(enclosed(Path::new("../evil")), None);
        assert_eq!(enclosed(Path::new("./a/b")), Some(PathBuf::from("a/b")));
        fs::remove_dir_all(&dir).missing_ok().log_err();
    }

    #[test]
    fn seven_zip_unpacks_what_it_keeps() {
        let dir = scratch("7z");
        let archive = dir.join("tiny.7z");
        fs::write(&archive, include_bytes!("testdata/tiny.7z")).unwrap();
        let out = dir.join("out");
        let keep = |p: &Path| p.extension().is_some() && p.starts_with("tool/bin");
        unpack(&archive, &out, &keep, &AtomicBool::new(false)).unwrap();
        assert_eq!(fs::read(out.join("tool/bin/keep.txt")).unwrap(), b"kept");
        assert!(!out.join("tool/skip.txt").exists());
        fs::remove_dir_all(&dir).missing_ok().log_err();
    }

    #[test]
    fn cancel_ends_a_tool_that_prints_nothing() {
        let cancel = AtomicBool::new(true);
        #[cfg(windows)]
        let (quiet, args) = (
            Path::new(r"C:\Windows\System32\ping.exe"),
            ["-n", "30", "127.0.0.1"],
        );
        #[cfg(unix)]
        let (quiet, args) = (Path::new("/bin/sleep"), ["30"]);
        let args = args.map(std::ffi::OsStr::new);
        let err = run(quiet, &args, &cancel, &mut |_| {}).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    }
}
