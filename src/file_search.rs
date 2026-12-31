//! File search's index (`files`), kept for the launcher: which places it reads, reading them, and
//! searching them. There is no watching of the disk: the index catches up on a thread of its own
//! when breve starts, unhurried, and each time the launcher opens. The rules are in
//! `model::launcher::files`; the launcher's rows and its page of files are `launcher::files`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

pub(crate) use files::Pace;
use files::{Index, Library, Query, Scope};
use model::launcher::files::Places;
use model::launcher::frecency::Frecency;

use crate::launcher::{folder, store};
use crate::log::{LogErr, log};

const PLACES: &str = "file-search.json";

static STATE: Mutex<State> = Mutex::new(State {
    index: None,
    is_reading: false,
    is_of_others: false,
    is_too_much: false,
    again: false,
    waiting: Vec::new(),
    stop: None,
});
/// Only the reading thread takes it, for as long as it reads.
static LIBRARY: Mutex<Option<Library>> = Mutex::new(None);
static CHOSEN: OnceLock<Mutex<Places>> = OnceLock::new();

struct State {
    index: Option<Arc<Index>>,
    is_reading: bool,
    /// The index is still of places chosen before.
    is_of_others: bool,
    /// The chosen places have more files than an index can hold.
    is_too_much: bool,
    /// Asked for while it was reading: what changed since may be behind it.
    again: bool,
    waiting: Vec<async_channel::Sender<()>>,
    /// Set for a reading of places no longer chosen.
    stop: Option<Arc<AtomicBool>>,
}

/// What the index is good for now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    /// No place is chosen, or breve keeps nothing on disk.
    Off,
    /// The chosen places are read for the first time.
    Reading,
    /// With so many files and folders.
    Ready(usize),
    /// The chosen places have more files than an index can hold.
    TooMany,
}

/// A file or folder found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    pub path: PathBuf,
    pub name: String,
    pub is_folder: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|err| err.into_inner())
}

fn chosen() -> &'static Mutex<Places> {
    CHOSEN.get_or_init(|| {
        let read = folder().and_then(|folder| std::fs::read_to_string(folder.join(PLACES)).ok());
        Mutex::new(read.map_or_else(Places::default, |text| Places::from_json(&text)))
    })
}

/// The places read, as chosen in the settings.
pub(crate) fn places() -> Places {
    lock(chosen()).clone()
}

/// Change the places read. The results are of the old ones until [`refresh`] has read the new.
pub(crate) fn change_places(change: impl FnOnce(&mut Places)) {
    let mut places = lock(chosen());
    let before = places.clone();
    change(&mut places);
    if *places == before {
        return;
    }
    store::save(PLACES, &places.to_json());
    drop(places);
    let mut state = lock(&STATE);
    state.is_of_others = true;
    state.is_too_much = false;
    if let Some(stop) = &state.stop {
        stop.store(true, Ordering::Relaxed);
    }
}

/// The user's own folder.
pub(crate) fn home() -> Option<PathBuf> {
    std::env::home_dir()
}

/// Switch on the computer's own drives not seen before.
fn meet_drives() {
    let drives = files::built_in_drives();
    let mut places = lock(chosen());
    if places.meet(&drives) {
        store::save(PLACES, &places.to_json());
    }
}

fn scope() -> Scope {
    let places = places();
    let home = home();
    Scope {
        roots: places.roots(home.as_deref()),
        // Switched off, it isn't read as a part of its drive either.
        without: (home.filter(|_| !places.home).into_iter())
            .chain(places.left_out)
            .collect(),
        hidden: places.hidden,
        caches: false,
    }
}

pub(crate) fn status() -> Status {
    let state = lock(&STATE);
    match &state.index {
        _ if state.is_too_much => Status::TooMany,
        Some(_) if state.is_reading && state.is_of_others => Status::Reading,
        Some(index) => Status::Ready(index.len()),
        None if state.is_reading => Status::Reading,
        None => Status::Off,
    }
}

/// Bring the index up to the disks as they are, on a thread of its own, at `pace`. The receiver is told each
/// time there is something new to search, and closed at the end.
pub(crate) fn refresh(pace: Pace) -> async_channel::Receiver<()> {
    let (sender, receiver) = async_channel::unbounded();
    // Scripted runs keep nothing, so they read nobody's files either.
    if folder().is_none() {
        return receiver;
    }
    let mut state = lock(&STATE);
    state.waiting.push(sender);
    if state.is_reading {
        state.again = true;
        return receiver;
    }
    let started = std::thread::Builder::new()
        .name("breve-files".into())
        .spawn(move || read(pace));
    match started {
        Ok(_) => state.is_reading = true,
        Err(err) => {
            state.waiting.clear();
            eprintln!("breve: could not start reading files: {err}");
        }
    }
    receiver
}

fn read(mut pace: Pace) {
    let mut library = lock(&LIBRARY);
    loop {
        let stop = Arc::new(AtomicBool::new(false));
        lock(&STATE).stop = Some(stop.clone());
        catch_up(&mut library, pace, &stop);
        // Asked for again, someone is waiting for it.
        pace = Pace::Now;
        let mut state = lock(&STATE);
        if !std::mem::take(&mut state.again) && !stop.load(Ordering::Relaxed) {
            state.is_reading = false;
            state.stop = None;
            state.waiting.clear();
            return;
        }
    }
}

fn catch_up(library: &mut Option<Library>, pace: Pace, stop: &AtomicBool) {
    meet_drives();
    let scope = scope();
    if scope.roots.is_empty() {
        *library = None;
        return publish(None);
    }
    let library = match library {
        Some(library) => {
            if *library.scope() != scope {
                library.set_scope(scope);
            }
            library
        }
        None => {
            let folder = folder().map(|folder| folder.join("files"));
            if let Some(folder) = &folder {
                std::fs::create_dir_all(folder).log_err();
            }
            library.insert(Library::open(folder, scope))
        }
    };
    if library.index().is_none() {
        lock(&STATE).is_of_others = true;
        read_home_first(library.scope(), pace, stop);
    }
    // The index as it was left serves until this has caught up, and one of other places until
    // these are read.
    if let Some(index) = library.index() {
        publish(Some(index));
    }
    let started = std::time::Instant::now();
    let read = library.refresh(pace, stop);
    lock(&STATE).is_too_much = library.is_too_much();
    match read {
        Ok(changed) if !stop.load(Ordering::Relaxed) => {
            lock(&STATE).is_of_others = false;
            publish(library.index());
            let count = library.index().map_or(0, |index| index.len());
            log(&format!(
                "files read in {:?}: {count}, changed {changed}",
                started.elapsed()
            ));
        }
        Ok(_) => {}
        Err(err) => eprintln!("breve: could not read the files to search: {err}"),
    }
    if library.tidy().log_err() == Some(true) {
        publish(library.index());
    }
}

/// The user's own folder takes seconds, and whole drives can take minutes: with nothing to search
/// yet, search that until they are read.
fn read_home_first(scope: &Scope, pace: Pace, stop: &AtomicBool) {
    let Some(home) = home().filter(|home| scope.roots.contains(home)) else {
        return;
    };
    if scope.roots.len() < 2 || lock(&STATE).index.is_some() {
        return;
    }
    let scope = Scope {
        roots: vec![home],
        ..scope.clone()
    };
    let mut library = Library::open(None, scope);
    if library.refresh(pace, stop).log_err() == Some(true) {
        publish(library.index());
    }
}

/// Search this from now on.
fn publish(index: Option<Arc<Index>>) {
    let mut state = lock(&STATE);
    state.index = index;
    // One that is gone needs no telling.
    state.waiting.retain(|waiting| waiting.try_send(()).is_ok());
}

/// The likeliest `limit` files and folders for what was typed, those opened before first. Quick
/// enough for every keystroke.
pub(crate) fn search(typed: &str, limit: usize, opened: &Frecency, now: u64) -> Vec<Found> {
    let Some(index) = lock(&STATE).index.clone() else {
        return Vec::new();
    };
    let mut found: Vec<Found> = (index.search(&Query::new(typed), limit).into_iter())
        .map(|entry| Found {
            path: index.path_of(entry),
            name: String::from_utf8_lossy(index.name(entry)).into_owned(),
            is_folder: index.is_folder(entry),
        })
        .collect();
    let score = |found: &Found| opened.score(&model::launcher::files::id_of(&found.path), now);
    found.sort_by(|a, b| score(b).total_cmp(&score(a)));
    found
}
