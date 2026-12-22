//! The global shortcuts of the launcher's entries: which are registered, which another app has, and
//! what a press does. A command's runs it; an app's opens it, or brings its window forward if it
//! has one. The emoji picker, Magnify and Copy text have a shortcut of their own already (`KitShortcut`),
//! which is the one their rows show and change.

use std::sync::{Mutex, MutexGuard, OnceLock};

use async_channel::Sender;
use gpui::App;

use super::palette::now;
use super::{commands, emoji, index, palette, store};
use crate::kit_shortcut::{self, KitShortcut};
use crate::kits::{copy_text, magnify};
use crate::log::{LogErr, log};
use crate::os::{self, hotkey};
use model::hotkey::Hotkey;
use model::launcher::bindings::Bound;
use model::launcher::{Entry, Launch, running};

/// A pressed shortcut's entry, and the window in front then.
type Press = (String, usize);

static PRESSES: OnceLock<Sender<Press>> = OnceLock::new();
static ARMED: Mutex<Armed> = Mutex::new(Armed {
    bound: Vec::new(),
    refused: Vec::new(),
});

struct Armed {
    bound: Vec<Bound>,
    /// The entries whose keys another app has.
    refused: Vec<String>,
}

fn armed() -> MutexGuard<'static, Armed> {
    ARMED.lock().unwrap_or_else(|err| err.into_inner())
}

pub(super) fn start(cx: &mut App) {
    let (sender, presses) = async_channel::unbounded();
    PRESSES.set(sender).log_err();
    arm(cx);
    cx.spawn(async move |cx| {
        while let Ok((id, previous)) = presses.recv().await {
            cx.update(|cx| open(&id, previous, cx));
        }
    })
    .detach();
}

/// Register the shortcuts of the entries listed now: an app that is gone or a kit that is off
/// leaves its keys to others. Nothing changes if they already are.
pub(crate) fn arm(cx: &App) {
    let Some(presses) = PRESSES.get().cloned() else {
        return;
    };
    let (apps, commands) = (index::current(), commands::entries(cx));
    let listed = |id: &str| apps.iter().chain(&commands).any(|entry| entry.id == id);
    let mut wanted = store::bindings().shortcuts();
    wanted.retain(|bound| listed(&bound.id));
    let mut armed = armed();
    if armed.bound == wanted && armed.refused.is_empty() {
        return;
    }
    armed.refused = hotkey::arm_entries(&wanted, move |id| {
        let previous = os::foreground_window().0 as usize;
        presses.try_send((id.to_owned(), previous)).log_err();
    });
    armed.bound = wanted;
}

/// Whether another app has the keys of the entry's shortcut.
pub(super) fn refused(id: &str) -> bool {
    armed().refused.iter().any(|refused| refused == id)
}

/// The name of the entry `hotkey` opens.
pub(crate) fn entry_with(hotkey: Hotkey) -> Option<String> {
    (armed().bound.iter())
        .find(|bound| bound.hotkey == hotkey)
        .map(|bound| bound.name.clone())
}

/// The shortcut the entry's own kit registers.
pub(super) fn own(id: &str) -> Option<&'static KitShortcut> {
    match id {
        emoji::ID => Some(&emoji::SHORTCUT),
        "breve:magnify" => Some(&magnify::SHORTCUT),
        "breve:copy-text" => Some(&copy_text::SHORTCUT),
        _ => None,
    }
}

/// Who has a shortcut an entry is to be given.
pub(super) enum Holder {
    /// A feature of breve's, which keeps it.
    Feature(&'static str),
    /// The entry of this name, which can lose it.
    Entry(String),
}

/// Who beside the entry has `hotkey`.
pub(super) fn holder(id: &str, hotkey: Hotkey) -> Option<Holder> {
    let its_own = own(id).is_some_and(|shortcut| shortcut.get() == hotkey);
    if !its_own && let Some(slot) = kit_shortcut::holder(hotkey) {
        return Some(Holder::Feature(kit_shortcut::has_it(slot)));
    }
    (store::bindings().shortcut_holder(id, hotkey)).map(|name| Holder::Entry(name.to_owned()))
}

/// Give the entry `hotkey`, taking it from the one that has it. False if another app has the keys,
/// which leaves everything as it was.
pub(super) fn give(entry: &Entry, hotkey: Hotkey, cx: &App) -> bool {
    let before = store::bindings();
    let mut bindings = before.clone();
    let given = match own(&entry.id) {
        Some(shortcut) => {
            bindings.free(hotkey);
            store::set_bindings(bindings);
            arm(cx);
            let was = shortcut.get();
            shortcut.set(hotkey).log_err();
            let given = !shortcut.taken();
            if !given {
                shortcut.set(was).log_err();
            }
            given
        }
        None => {
            bindings.set_shortcut(&entry.id, &entry.name, Some(hotkey));
            store::set_bindings(bindings);
            arm(cx);
            !refused(&entry.id)
        }
    };
    if !given {
        store::set_bindings(before);
        arm(cx);
    }
    given
}

/// Take the entry's shortcut away.
pub(super) fn remove(entry: &Entry, cx: &App) {
    let mut bindings = store::bindings();
    bindings.set_shortcut(&entry.id, &entry.name, None);
    store::set_bindings(bindings);
    arm(cx);
}

/// The entry's shortcut was pressed.
fn open(id: &str, previous: usize, cx: &mut App) {
    log(&format!("launcher shortcut {id}"));
    // Pressed over the open launcher, what was in front is what the launcher opened over.
    let previous = palette::dismiss(cx).unwrap_or(previous);
    store::record(id, now());
    if id.starts_with("breve:") {
        return commands::run(id, previous, cx);
    }
    let entries = index::current();
    let Some(entry) = entries.iter().find(|entry| entry.id == id).cloned() else {
        return;
    };
    let spawned = std::thread::Builder::new()
        .name("breve-app-shortcut".into())
        .spawn(move || {
            let open = os::running::windows();
            let front = os::running::front(&open, previous);
            match running::window(&entry, &entries, &open, front) {
                Some(window) => {
                    log(&format!("launcher shortcut brings {} forward", entry.id));
                    os::running::bring_forward(window);
                }
                None => os::launch::open(&entry, Launch::Normal),
            }
        });
    spawned.log_err();
}
