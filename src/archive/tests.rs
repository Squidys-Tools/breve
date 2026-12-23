use super::*;
use std::io::Read;
use std::sync::atomic::AtomicBool;

static GO: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(true);

/// A watch that tells no one, cancelled from the start if `cancelled`.
fn watch(cancelled: bool) -> Watch<'static> {
    let cancel = if cancelled { &STOP } else { &GO };
    Watch::new(cancel, Box::leak(Box::new(|_| {})))
}

/// A scratch folder of its own under the temp dir, removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("breve-zip-{}-{tag}", std::process::id()));
        fs::remove_dir_all(&dir).missing_ok().log_err();
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).missing_ok().log_err();
    }
}

fn entries(zip: &Path) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(File::open(zip).unwrap()).unwrap();
    let mut out = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).unwrap();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        out.push((entry.name().unwrap().into_owned(), data));
    }
    out.sort();
    out
}

#[test]
fn a_file_is_zipped_beside_itself_and_never_over_another() {
    let scratch = Scratch::new("file");
    let source = scratch.0.join("report.txt");
    fs::write(&source, b"hello").unwrap();
    fs::write(scratch.0.join("report.zip"), b"not ours").unwrap();

    let zip = compress(&source, &mut watch(false)).unwrap();
    assert_eq!(zip, scratch.0.join("report (2).zip"));
    assert_eq!(entries(&zip), [("report.txt".into(), b"hello".to_vec())]);
    assert_eq!(fs::read(scratch.0.join("report.zip")).unwrap(), b"not ours");
}

#[test]
fn a_folder_is_zipped_whole_under_its_own_name() {
    let scratch = Scratch::new("dir");
    let source = scratch.0.join("photos");
    fs::create_dir_all(source.join("2024")).unwrap();
    fs::write(source.join("a.jpg"), b"a").unwrap();
    fs::write(source.join("2024").join("b.jpg"), b"b").unwrap();

    let zip = compress(&source, &mut watch(false)).unwrap();
    assert_eq!(zip, scratch.0.join("photos.zip"));
    assert_eq!(
        entries(&zip),
        [
            ("photos/".into(), Vec::new()),
            ("photos/2024/".into(), Vec::new()),
            ("photos/2024/b.jpg".into(), b"b".to_vec()),
            ("photos/a.jpg".into(), b"a".to_vec()),
        ]
    );
}

#[test]
fn files_with_the_same_name_are_zipped_side_by_side() {
    let scratch = Scratch::new("many");
    for dir in ["x", "y"] {
        fs::create_dir_all(scratch.0.join(dir)).unwrap();
        fs::write(scratch.0.join(dir).join("a.jpg"), dir).unwrap();
    }
    let out = scratch.0.join("Archive.zip");
    File::create(&out).unwrap();
    let sources = [
        scratch.0.join("x").join("a.jpg"),
        scratch.0.join("y").join("a.jpg"),
    ];
    compress_files(&sources, &out, &mut watch(false)).unwrap();
    assert_eq!(
        entries(&out),
        [
            ("a (2).jpg".into(), b"y".to_vec()),
            ("a.jpg".into(), b"x".to_vec())
        ]
    );
}

#[test]
fn several_files_are_zipped_into_one_named_after_the_first() {
    let scratch = Scratch::new("all");
    let (a, b) = (scratch.0.join("a.txt"), scratch.0.join("b"));
    fs::write(&a, b"a").unwrap();
    fs::create_dir_all(&b).unwrap();
    fs::write(b.join("c.txt"), b"c").unwrap();
    fs::write(scratch.0.join("a.zip"), b"not ours").unwrap();

    let zip = compress_all(&[a, b], &mut watch(false)).unwrap();
    assert_eq!(zip, scratch.0.join("a (2).zip"));
    assert_eq!(
        entries(&zip),
        [
            ("a.txt".into(), b"a".to_vec()),
            ("b/".into(), Vec::new()),
            ("b/c.txt".into(), b"c".to_vec()),
        ]
    );
    assert_eq!(fs::read(scratch.0.join("a.zip")).unwrap(), b"not ours");
}

/// A zip at `path` holding `files` (name and bytes), written as they are named.
fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for (name, data) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn a_zip_is_extracted_beside_itself_and_never_over_anything() {
    let scratch = Scratch::new("extract");
    let zip = scratch.0.join("photos.zip");
    make_zip(&zip, &[("a.jpg", b"a"), ("2024/b.jpg", b"b")]);
    fs::create_dir_all(scratch.0.join("photos")).unwrap();

    let dir = extract(&zip, &mut watch(false)).unwrap();
    assert_eq!(dir, scratch.0.join("photos (2)"));
    assert_eq!(fs::read(dir.join("a.jpg")).unwrap(), b"a");
    assert_eq!(fs::read(dir.join("2024").join("b.jpg")).unwrap(), b"b");
    assert_eq!(fs::read_dir(scratch.0.join("photos")).unwrap().count(), 0);
}

#[test]
fn a_zip_that_climbs_out_extracts_nothing() {
    let scratch = Scratch::new("slip");
    let zip = scratch.0.join("evil.zip");
    make_zip(&zip, &[("fine.txt", b"x"), ("../escaped.txt", b"x")]);

    assert!(extract(&zip, &mut watch(false)).is_err());
    let left: Vec<_> = fs::read_dir(&scratch.0)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["evil.zip"]);
}

#[test]
fn a_failed_zip_leaves_nothing_behind() {
    let scratch = Scratch::new("fail");
    let source = scratch.0.join("gone.txt");
    assert!(compress(&source, &mut watch(false)).is_err());

    // A file another process holds open without sharing fails mid-zip. Unix has no such lock,
    // and root reads past any permission, so only Windows checks this half.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let locked = scratch.0.join("photos");
        fs::create_dir_all(&locked).unwrap();
        let held = locked.join("held.bin");
        fs::write(&held, b"x").unwrap();
        let _hold = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&held)
            .unwrap();
        assert!(compress(&locked, &mut watch(false)).is_err());
        let left: Vec<_> = fs::read_dir(&scratch.0)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, ["photos"]);
    }
}

#[test]
fn a_cancelled_zip_or_extraction_leaves_nothing_behind() {
    let scratch = Scratch::new("cancel");
    let zip = scratch.0.join("photos.zip");
    make_zip(&zip, &[("a.jpg", b"a")]);
    let other = scratch.0.join("other.txt");
    fs::write(&other, b"x").unwrap();

    let err = extract(&zip, &mut watch(true)).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    let err = compress_all(&[other, zip], &mut watch(true)).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    let mut left: Vec<_> = fs::read_dir(&scratch.0)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["other.txt", "photos.zip"]);
}

#[test]
fn a_zip_never_holds_itself() {
    let scratch = Scratch::new("itself");
    let folder = scratch.0.join("photos");
    fs::create_dir_all(&folder).unwrap();
    let inside = folder.join("a.txt");
    fs::write(&inside, b"a").unwrap();

    let zip = compress_all(&[inside, folder.clone()], &mut watch(false)).unwrap();
    assert_eq!(zip, folder.join("a.zip"));
    let names: Vec<String> = entries(&zip).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["a.txt", "photos/", "photos/a.txt"]);
}

#[test]
fn a_zip_that_lies_about_its_size_is_refused() {
    let scratch = Scratch::new("lies");
    let source = scratch.0.join("zeros");
    fs::write(&source, vec![0; 100_000]).unwrap();
    let zip = compress(&source, &mut watch(false)).unwrap();
    let mut bytes = fs::read(&zip).unwrap();
    // The size it claims to unpack to, in both of the zip's headers.
    let size = 100_000u32.to_le_bytes();
    let claims: Vec<usize> = (0..bytes.len() - 4)
        .filter(|&at| bytes[at..at + 4] == size)
        .collect();
    assert_eq!(claims.len(), 2);
    let claim = |bytes: &mut [u8], size: u32| {
        for &at in &claims {
            bytes[at..at + 4].copy_from_slice(&size.to_le_bytes());
        }
    };

    claim(&mut bytes, 10);
    fs::write(&zip, &bytes).unwrap();
    let err = extract(&zip, &mut watch(false)).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    assert!(!scratch.0.join("zeros (2)").exists(), "nothing is left");
}
