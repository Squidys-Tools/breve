//! The launcher's favorites, frecency, aliases and shortcuts, and the emoji pinned and how often each was picked, read
//! once and kept beside its index. Scripted runs have no cache folder; there they live in memory only.

use std::path::Path;
use std::sync::{Mutex, OnceLock};

use crate::log::LogErr;
use model::calc::history::History;
use model::launcher::bindings::Bindings;
use model::launcher::favorites::Favorites;
use model::launcher::frecency::Frecency;

#[derive(Default)]
struct Store {
    favorites: Favorites,
    frecency: Frecency,
    bindings: Bindings,
    /// By each emoji's default-tone glyph.
    emoji: Frecency,
    emoji_pins: Favorites,
    calculations: History,
    /// By the ids of files opened from the launcher.
    files: Frecency,
}

static STORE: OnceLock<Mutex<Store>> = OnceLock::new();

fn store() -> &'static Mutex<Store> {
    STORE.get_or_init(|| Mutex::new(load()))
}

fn lock() -> std::sync::MutexGuard<'static, Store> {
    store().lock().unwrap_or_else(|err| err.into_inner())
}

pub(crate) fn favorites() -> Favorites {
    lock().favorites.clone()
}

pub(crate) fn frecency() -> Frecency {
    lock().frecency.clone()
}

pub(crate) fn record(id: &str, now: u64) {
    let mut store = lock();
    store.frecency.record(id, now);
    save("frecency.json", &store.frecency.to_json());
}

/// The aliases and shortcuts the user gave entries.
pub(super) fn bindings() -> Bindings {
    lock().bindings.clone()
}

pub(super) fn set_bindings(bindings: Bindings) {
    let mut store = lock();
    store.bindings = bindings;
    save("bindings.json", &store.bindings.to_json());
}

pub(crate) fn emoji_frecency() -> Frecency {
    lock().emoji.clone()
}

pub(crate) fn emoji_pins() -> Favorites {
    lock().emoji_pins.clone()
}

/// Pin or unpin the emoji `id`; whether it is pinned now.
pub(crate) fn toggle_emoji_pin(id: &str) -> bool {
    let mut store = lock();
    let pinned = store.emoji_pins.toggle(id);
    save("emoji-pins.json", &store.emoji_pins.to_json());
    pinned
}

/// Move a pinned emoji by `delta` places; false when it is not pinned.
pub(crate) fn move_emoji_pin(id: &str, delta: isize) -> bool {
    let mut store = lock();
    if !store.emoji_pins.contains(id) {
        return false;
    }
    store.emoji_pins.move_by(id, delta);
    save("emoji-pins.json", &store.emoji_pins.to_json());
    true
}

pub(crate) fn record_emoji(id: &str, now: u64) {
    let mut store = lock();
    store.emoji.record(id, now);
    save("emoji.json", &store.emoji.to_json());
}

pub(crate) fn calculations() -> History {
    lock().calculations.clone()
}

pub(crate) fn record_calculation(question: &str, answer: &str, now: u64) {
    let mut store = lock();
    store.calculations.record(question, answer, now);
    save("calculator-history.json", &store.calculations.to_json());
}

pub(crate) fn forget_calculation(question: &str) {
    let mut store = lock();
    store.calculations.remove(question);
    save("calculator-history.json", &store.calculations.to_json());
}

/// How often each file was opened from the launcher.
pub(crate) fn opened_files() -> Frecency {
    lock().files.clone()
}

pub(crate) fn record_file(id: &str, now: u64) {
    let mut store = lock();
    store.files.record(id, now);
    save("files.json", &store.files.to_json());
}

/// Toggle `id` as a favorite; whether it is one now.
pub(crate) fn toggle_favorite(id: &str) -> bool {
    let mut store = lock();
    let favorite = store.favorites.toggle(id);
    save("favorites.json", &store.favorites.to_json());
    favorite
}

/// Move a favorite by `delta` places; false when it is not one.
pub(crate) fn move_favorite(id: &str, delta: isize) -> bool {
    let mut store = lock();
    if !store.favorites.contains(id) {
        return false;
    }
    store.favorites.move_by(id, delta);
    save("favorites.json", &store.favorites.to_json());
    true
}

fn load() -> Store {
    let Some(folder) = super::cache::folder() else {
        return Store::default();
    };
    Store {
        favorites: read(&folder.join("favorites.json"), Favorites::from_json),
        frecency: read(&folder.join("frecency.json"), Frecency::from_json),
        bindings: read(&folder.join("bindings.json"), Bindings::from_json),
        emoji: read(&folder.join("emoji.json"), Frecency::from_json),
        emoji_pins: read(&folder.join("emoji-pins.json"), Favorites::from_json),
        calculations: read(&folder.join("calculator-history.json"), History::from_json),
        files: read(&folder.join("files.json"), Frecency::from_json),
    }
}

fn read<T: Default>(file: &Path, parse: impl FnOnce(&str) -> T) -> T {
    match std::fs::read_to_string(file) {
        Ok(text) => parse(&text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => T::default(),
        Err(err) => {
            eprintln!("breve: could not read {}: {err}", file.display());
            T::default()
        }
    }
}

pub(crate) fn save(name: &str, json: &str) {
    let Some(file) = super::cache::folder().map(|folder| folder.join(name)) else {
        return;
    };
    write(&file, json).log_err();
}

/// Through a temp file renamed over the real one, so a kill never leaves half of it.
fn write(file: &Path, json: &str) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, file)
}
