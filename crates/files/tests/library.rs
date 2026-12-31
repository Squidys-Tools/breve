//! The index against real folders: built, kept, and caught up with what changes in them.

#![expect(clippy::unwrap_used, reason = "a test's helpers fail the test")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use files::{Library, Pace, Query, Scope};

/// A folder of the test's own, gone when it ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("breve-files-{}-{name}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        // Its long name, which on some Windows accounts isn't what the variable says.
        Folder(fs::canonicalize(&path).map_or(path, plain))
    }

    fn write(&self, file: &str) {
        let path = self.0.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn plain(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy().into_owned();
    PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
}

fn scope(root: &Path) -> Scope {
    Scope {
        roots: vec![root.to_owned()],
        ..Scope::default()
    }
}

fn found(library: &Library, root: &Path, query: &str) -> Vec<String> {
    let index = library.index().unwrap();
    let mut found: Vec<String> = (index.search(&Query::new(query), 50).into_iter())
        .map(|entry| index.path_of(entry))
        .inspect(|path| assert!(path.exists(), "{path:?}"))
        .map(|path| {
            path.strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    found.sort();
    found
}

fn refresh(library: &mut Library) -> bool {
    library.refresh(Pace::Now, &AtomicBool::new(false)).unwrap()
}

#[test]
fn the_index_follows_the_disk_and_outlives_a_run() {
    let disk = Folder::new("disk");
    let kept = Folder::new("kept");
    let open = || Library::open(Some(kept.0.clone()), scope(&disk.0));
    disk.write("Work/Acme/invoice 1.pdf");
    disk.write("Work/Über uns.txt");
    disk.write("node_modules/invoice.js");
    disk.write(".secret/invoice.txt");
    disk.write("made/invoice.o");
    disk.write("made/CACHEDIR.TAG");

    let mut library = open();
    assert!(library.index().is_none());
    assert!(refresh(&mut library));
    let search = |library: &Library, query: &str| found(library, &disk.0, query);
    assert_eq!(search(&library, "invoice"), ["Work/Acme/invoice 1.pdf"]);
    assert_eq!(search(&library, "uber"), ["Work/Über uns.txt"]);
    assert!(!refresh(&mut library), "nothing changed");

    disk.write("Work/Globex/2026/invoice 2.pdf");
    fs::remove_file(disk.0.join("Work/Über uns.txt")).unwrap();
    fs::rename(disk.0.join("Work/Acme"), disk.0.join("Work/Initech")).unwrap();
    let after = [
        "Work/Globex/2026/invoice 2.pdf",
        "Work/Initech/invoice 1.pdf",
    ];
    assert!(refresh(&mut library));
    assert_eq!(search(&library, "invoice"), after);
    assert!(search(&library, "uber").is_empty());
    assert!(search(&library, "folder:acme").is_empty());

    // One still open keeps its file on Windows.
    drop(library);
    // The next run opens the index as it was built, and finds the same changes again.
    let mut library = open();
    assert_eq!(library.index().unwrap().len(), 5);
    assert!(refresh(&mut library));
    assert_eq!(search(&library, "invoice"), after);

    drop(library);
    // Another scope is another index.
    let other = Scope {
        hidden: true,
        without: vec![disk.0.join("Work")],
        ..scope(&disk.0)
    };
    let mut library = Library::open(Some(kept.0.clone()), other);
    assert!(library.index().is_none());
    assert!(refresh(&mut library));
    assert_eq!(search(&library, "invoice"), [".secret/invoice.txt"]);
    assert_eq!(
        fs::read_dir(&kept.0).unwrap().count(),
        1,
        "one index is kept"
    );
}

#[test]
fn many_changes_are_built_into_the_index() {
    let disk = Folder::new("many");
    let kept = Folder::new("many-kept");
    disk.write("first.txt");
    let mut library = Library::open(Some(kept.0.clone()), scope(&disk.0));
    refresh(&mut library);
    assert!(!library.tidy().unwrap());
    for at in 0..8_100 {
        disk.write(&format!("new/file {at}.txt"));
    }
    assert!(refresh(&mut library));
    assert!(library.tidy().unwrap());
    assert!(!library.index().unwrap().is_changed());
    assert_eq!(found(&library, &disk.0, "8099"), ["new/file 8099.txt"]);
    assert_eq!(found(&library, &disk.0, "first"), ["first.txt"]);
}

#[test]
fn a_damaged_index_is_built_again() {
    let disk = Folder::new("damaged");
    let kept = Folder::new("damaged-kept");
    disk.write("a.txt");
    refresh(&mut Library::open(Some(kept.0.clone()), scope(&disk.0)));
    let file = fs::read_dir(&kept.0)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let whole = fs::read(&file).unwrap();
    fs::write(&file, &whole[..whole.len() / 2]).unwrap();
    let mut library = Library::open(Some(kept.0.clone()), scope(&disk.0));
    assert!(library.index().is_none());
    assert!(refresh(&mut library));
    assert_eq!(found(&library, &disk.0, "a.txt"), ["a.txt"]);
}

#[test]
fn a_change_of_places_reads_only_what_is_new() {
    let disk = Folder::new("places");
    let kept = Folder::new("places-kept");
    for file in [
        "drive/Work/a note.txt",
        "drive/Work/old/b note.txt",
        "drive/Work/old/keep/c note.txt",
        "stick/Photos/d note.txt",
    ] {
        disk.write(file);
    }
    // A part at a time: a path with slashes can't be opened by its long form on Windows.
    let path = |folder: &&str| -> PathBuf { disk.0.join(folder).iter().collect() };
    let of = |roots: &[&str], without: &[&str]| Scope {
        roots: roots.iter().map(path).collect(),
        without: without.iter().map(path).collect(),
        ..Scope::default()
    };
    let files = || fs::read_dir(&kept.0).unwrap().next().unwrap().unwrap();
    let mut library = Library::open(Some(kept.0.clone()), of(&["drive"], &[]));
    refresh(&mut library);
    let built = files().file_name();
    let (a, b, c, d) = (
        "drive/Work/a note.txt",
        "drive/Work/old/b note.txt",
        "drive/Work/old/keep/c note.txt",
        "stick/Photos/d note.txt",
    );
    let old = ["drive/Work/old"];
    let cases: [(Scope, &[&str]); 8] = [
        (of(&["drive", "stick"], &[]), &[a, b, c, d]),
        (of(&["drive", "drive/Work", "stick"], &[]), &[a, b, c, d]),
        (of(&["drive", "stick"], &old), &[a, d]),
        (of(&["drive", "drive/Work/old/keep"], &old), &[a, c]),
        (of(&["drive"], &[]), &[a, b, c]),
        (of(&["drive/Work/old", "stick"], &[]), &[b, c, d]),
        (of(&["."], &[]), &[a, b, c, d]),
        (of(&["drive"], &[]), &[a, b, c]),
    ];
    for (scope, expected) in cases {
        library.set_scope(scope.clone());
        assert!(library.index().is_some(), "the old one serves meanwhile");
        refresh(&mut library);
        assert_eq!(found(&library, &disk.0, "note"), expected, "{scope:?}");
        assert!(!refresh(&mut library), "nothing changed");
        assert_eq!(files().file_name(), built, "nothing was built again");
        // A later run starts from the index as it was built, and gets there too.
        let mut later = Library::open(Some(kept.0.clone()), scope.clone());
        assert!(later.index().is_some());
        refresh(&mut later);
        assert_eq!(found(&later, &disk.0, "note"), expected, "{scope:?}");
        // A place is no file of its own to find, as those built in are not.
        let count = library.index().unwrap().len();
        assert_eq!(count, later.index().unwrap().len());
    }
}

#[test]
fn a_large_place_is_built_in_and_a_stopped_change_leaves_the_index_alone() {
    let disk = Folder::new("large");
    let kept = Folder::new("large-kept");
    disk.write("small/first.txt");
    for at in 0..8_100 {
        disk.write(&format!("big/in/file {at}.txt"));
    }
    let of = |roots: &[&str]| Scope {
        roots: roots.iter().map(|root| disk.0.join(root)).collect(),
        ..Scope::default()
    };
    let mut library = Library::open(Some(kept.0.clone()), of(&["small"]));
    refresh(&mut library);
    library.set_scope(of(&["small", "big"]));
    assert!(!library.refresh(Pace::Now, &AtomicBool::new(true)).unwrap());
    assert_eq!(library.index().unwrap().len(), 1);
    assert!(refresh(&mut library));
    assert!(!library.index().unwrap().is_changed());
    assert_eq!(found(&library, &disk.0, "8099"), ["big/in/file 8099.txt"]);
    assert_eq!(found(&library, &disk.0, "first"), ["small/first.txt"]);

    let mut later = Library::open(Some(kept.0.clone()), of(&["small", "big"]));
    assert!(!refresh(&mut later), "it was kept with its places");
    later.set_scope(of(&["small"]));
    assert!(refresh(&mut later));
    assert_eq!(later.index().unwrap().len(), 1);
    assert!(later.tidy().unwrap());
    assert_eq!(found(&later, &disk.0, "first"), ["small/first.txt"]);
}
