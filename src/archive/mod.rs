//! Compress to .zip and extract a .zip: ledge files zipped beside the originals, a zip unpacked
//! into a folder beside it.
//!
//! Reads and writes every byte of it, so run it on a worker thread, never the UI thread: [`job`]
//! runs one, with its progress on screen. A [`Watch`] counts the bytes and stops a cancelled one.

pub(crate) mod job;
mod watch;

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::log::{LogErr, MissingOk};
use crate::os::{self, sysinfo::room};
use model::archive::{entry_name, entry_path, extract_paths, zip_paths};
pub(crate) use watch::Watch;
use watch::copy;

/// Zip `source` into a new file beside it (`report.zip`, or `report (2).zip` if that is taken)
/// and return its path. A folder is zipped whole, under its own name, as Explorer does. On any
/// failure the new file is deleted again, so nothing half-written is left behind.
pub fn compress(source: &Path, watch: &mut Watch) -> io::Result<PathBuf> {
    let is_dir = fs::metadata(source)?.is_dir();
    let total = measure(&[source.to_path_buf()], watch)?;
    watch.start(total);
    let (base, candidates) = source
        .parent()
        .zip(zip_paths(source, is_dir))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no folder to zip it into"))?;
    let (path, file) = reserve(candidates)?;
    let written = write(base, source, is_dir, (&path, file), watch);
    if written.is_err() {
        fs::remove_file(&path).missing_ok().log_err();
    }
    written.map(|()| path)
}

/// Zip `sources` into one new file beside the first, named after it as [`compress`] names a
/// zip of it alone. One source is [`compress`].
pub fn compress_all(sources: &[PathBuf], watch: &mut Watch) -> io::Result<PathBuf> {
    let [first, rest @ ..] = sources else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "nothing to zip",
        ));
    };
    if rest.is_empty() {
        return compress(first, watch);
    }
    let candidates = zip_paths(first, fs::metadata(first)?.is_dir())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no folder to zip it into"))?;
    let (path, file) = reserve(candidates)?;
    drop(file);
    let written = compress_files(sources, &path, watch);
    if written.is_err() {
        fs::remove_file(&path).missing_ok().log_err();
    }
    written.map(|()| path)
}

/// Extract the zip at `zip` into a new folder beside it, named after it (`photos`, or
/// `photos (2)` if that is taken), and return the folder. Nothing is overwritten, and an entry
/// that would land outside the folder fails the whole extraction, as does a zip with more in it
/// than the disk has room for or than it says; on any failure the folder is deleted again. Links
/// inside the zip are left out, as [`compress`] leaves them out.
pub fn extract(zip: &Path, watch: &mut Watch) -> io::Result<PathBuf> {
    let mut archive = ZipArchive::new(BufReader::new(File::open(zip)?))?;
    let mut total = 0u64;
    for index in 0..archive.len() {
        total = total.saturating_add(archive.by_index_raw(index)?.size());
    }
    let room = zip.parent().and_then(|folder| room(folder).log_err());
    // Some network mounts can't say, and answer with a disk of no size at all.
    if room.is_some_and(|room| room.total > 0 && total > room.available) {
        return Err(io::Error::new(
            io::ErrorKind::StorageFull,
            "not enough free space to extract it",
        ));
    }
    watch.start(total);
    let candidates = extract_paths(zip)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no folder to extract into"))?;
    let dir = reserve_dir(candidates)?;
    let unpacked = unpack(&mut archive, &dir, watch);
    if unpacked.is_err() {
        fs::remove_dir_all(&dir).missing_ok().log_err();
    }
    unpacked.map(|()| dir)
}

fn unpack(
    archive: &mut ZipArchive<BufReader<File>>,
    dir: &Path,
    watch: &mut Watch,
) -> io::Result<()> {
    for index in 0..archive.len() {
        watch.count(0)?;
        let mut entry = archive.by_index(index)?;
        if entry.is_symlink() {
            continue;
        }
        let name = entry.name()?.into_owned();
        let target = (entry_path(&name))
            .map(|relative| dir.join(relative))
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, format!("unsafe entry {name:?}"))
            })?;
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)?;
        // One byte over what it said it holds is enough to tell a zip that lies about its size, and
        // could fill the disk after all.
        let said = entry.size().saturating_add(1);
        let mut entry = (&mut entry).take(said);
        copy(&mut entry, &mut out, watch)?;
        if entry.limit() == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{name:?} is larger than the zip says"),
            ));
        }
    }
    Ok(())
}

/// Create the first free folder of `candidates`; like [`reserve`], never one already there.
pub(crate) fn reserve_dir(candidates: impl Iterator<Item = PathBuf>) -> io::Result<PathBuf> {
    for path in candidates {
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free name for the folder",
    ))
}

/// Zip several files or folders into `out` (already created), each under its own name at the
/// top of the zip. Two sources with the same name keep both: the later is numbered, `a (2).jpg`.
pub fn compress_files(sources: &[PathBuf], out: &Path, watch: &mut Watch) -> io::Result<()> {
    let total = measure(sources, watch)?;
    watch.start(total);
    let file = OpenOptions::new().write(true).truncate(true).open(out)?;
    let mut zip = ZipWriter::new(BufWriter::new(file));
    let mut taken: Vec<String> = Vec::new();
    for source in sources {
        watch.count(0)?;
        let base = source
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no folder"))?;
        let own = name(base, source)?;
        let renamed = unique_name(&own, &taken);
        taken.push(renamed.clone());
        if fs::metadata(source)?.is_dir() {
            if renamed != own {
                return Err(io::Error::other(format!("Two folders are called {own}")));
            }
            add_dir(&mut zip, base, source, out, watch)?;
        } else {
            let mut reader = File::open(source)?;
            let meta = reader.metadata()?;
            let options = options(&meta).large_file(meta.len() >= u64::from(u32::MAX));
            zip.start_file(renamed, options)?;
            copy(&mut reader, &mut zip, watch)?;
        }
    }
    zip.finish()?.flush()
}

/// `name`, or the first of `name (2)`, `name (3)` .. not in `taken`, keeping the extension.
fn unique_name(name: &str, taken: &[String]) -> String {
    let free = |n: &String| !taken.iter().any(|t| t.eq_ignore_ascii_case(n));
    if free(&name.to_owned()) {
        return name.to_owned();
    }
    let (stem, ext) = match name.rfind('.') {
        Some(dot) if dot > 0 => (&name[..dot], &name[dot..]),
        _ => (name, ""),
    };
    (2..)
        .map(|n| format!("{stem} ({n}){ext}"))
        .find(free)
        .unwrap_or_else(|| name.to_owned())
}

/// Create the first free name of `candidates`. `create_new` claims it atomically, so a file that
/// appears there meanwhile is never overwritten.
pub(crate) fn reserve(candidates: impl Iterator<Item = PathBuf>) -> io::Result<(PathBuf, File)> {
    for path in candidates {
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free name for the file",
    ))
}

fn write(
    base: &Path,
    source: &Path,
    is_dir: bool,
    (out, file): (&Path, File),
    watch: &mut Watch,
) -> io::Result<()> {
    let mut zip = ZipWriter::new(BufWriter::new(file));
    if is_dir {
        add_dir(&mut zip, base, source, out, watch)?;
    } else {
        add_file(&mut zip, base, source, watch)?;
    }
    zip.finish()?.flush()
}

type Zip = ZipWriter<BufWriter<File>>;

/// The bytes of every file `sources` hold, leaving out links as [`add_dir`] does.
fn measure(sources: &[PathBuf], watch: &mut Watch) -> io::Result<u64> {
    let mut total = 0u64;
    for source in sources {
        watch.count(0)?;
        let meta = fs::metadata(source)?;
        if !meta.is_dir() {
            total = total.saturating_add(meta.len());
            continue;
        }
        let mut inside = Vec::new();
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                inside.push(entry.path());
            } else if !kind.is_symlink() {
                total = total.saturating_add(entry.metadata()?.len());
            }
        }
        total = total.saturating_add(measure(&inside, watch)?);
    }
    Ok(total)
}

/// Add `dir` and all in it but `out`, the zip being written: chosen with a file inside it, a folder
/// can hold the zip, which would then grow by its own bytes until the disk is full.
fn add_dir(
    zip: &mut Zip,
    base: &Path,
    dir: &Path,
    out: &Path,
    watch: &mut Watch,
) -> io::Result<()> {
    zip.add_directory(name(base, dir)?, options(&fs::metadata(dir)?))?;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        // Links and junctions are left out: following them can loop, or reach far outside.
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            add_dir(zip, base, &entry.path(), out, watch)?;
        } else if !is_out(&entry.path(), out)? {
            add_file(zip, base, &entry.path(), watch)?;
        }
    }
    Ok(())
}

/// Whether `path` is the zip `out`, though the two may spell their folder differently.
fn is_out(path: &Path, out: &Path) -> io::Result<bool> {
    Ok(path.file_name() == out.file_name() && fs::canonicalize(path)? == fs::canonicalize(out)?)
}

fn add_file(zip: &mut Zip, base: &Path, path: &Path, watch: &mut Watch) -> io::Result<()> {
    watch.count(0)?;
    let mut source = File::open(path)?;
    let meta = source.metadata()?;
    let options = options(&meta).large_file(meta.len() >= u64::from(u32::MAX));
    zip.start_file(name(base, path)?, options)?;
    copy(&mut source, zip, watch)
}

fn name(base: &Path, path: &Path) -> io::Result<String> {
    path.strip_prefix(base)
        .ok()
        .and_then(entry_name)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path outside the zip"))
}

fn options(meta: &Metadata) -> SimpleFileOptions {
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    match modified(meta) {
        Some(time) => options.last_modified_time(time),
        None => options,
    }
}

/// When the file was last written, in local time: a zip's timestamps have no time zone, and
/// Explorer reads them as local.
fn modified(meta: &Metadata) -> Option<zip::DateTime> {
    let local = os::clock::local(meta.modified().ok()?)?;
    zip::DateTime::from_date_and_time(
        local.year,
        local.month,
        local.day,
        local.hour,
        local.minute,
        local.second,
    )
    .ok()
}

#[cfg(test)]
mod tests;
