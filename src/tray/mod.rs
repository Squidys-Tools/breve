//! The notification-area icon and its menu.
//!
//! GPUI owns the main thread's message loop and gives no way into it, so the icon lives on
//! its own thread with a hidden window, like the mouse hook. It reaches the app through a
//! channel of [`TrayEvent`]; the app reaches it through [`show_menu`], [`set_ledge_count`]
//! and [`remove`]. The menu itself is a glass window on the UI thread ([`menu`]).

#[cfg(windows)]
mod icon;
#[cfg(target_os = "linux")]
#[path = "../linux/tray_icon.rs"]
mod icon;
pub(crate) mod lines;
pub(crate) mod menu;
pub(crate) mod menu_view;

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

use crate::log::LogErr;
use crate::settings::Setting;

use icon::hold_foreground;
pub use icon::{remove, set_icon, show_menu, spawn};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    /// Left click on the icon: open the ledge, or close it if it is open.
    Toggle,
    /// Right click on the icon, or on the notch: open the menu at `at` (physical screen
    /// pixels). `previous` is the window that was foreground before (as an address: `HWND` can't
    /// cross threads).
    Menu {
        at: (i32, i32),
        previous: usize,
    },
    /// "Show ledge" in the menu.
    Show,
    /// Clear the ledge (`--do clear-ledge`).
    ClearLedge,
    /// "Show stash": bring the stash up with what it holds, as a jiggle would.
    ShowStash,
    /// "Show floating player" or "Hide floating player".
    Player,
    /// A setting was switched to this value; it is saved already.
    Setting(Setting, bool),
    /// "Settings…": open the notch on its settings page, or turn to it.
    OpenSettings,
    /// Open the notch on the settings page's Store (`--do store`).
    OpenStore,
    /// A kit's line: the kit's place in the catalog, and the line's action.
    Kit(usize, u8),
    /// "Clipboard history": open the clipboard strip, to paste into `previous`.
    Clipboard(usize),
    /// "App launcher": open the launcher, to act in `previous`.
    Launcher(usize),
    /// "Lock screen": start `breve --lock` (Linux).
    Lock,
    /// Hand the user's headsets to a coding agent (`headset::report`, `--do add-headset`).
    AddHeadset,
    /// "Check for updates": look for a newer nightly now (`--do check-updates`).
    CheckUpdates,
    /// "Restart to update": install the downloaded nightly and start it.
    Update,
    Quit,
}

static LEDGE_COUNT: AtomicUsize = AtomicUsize::new(0);
static STASH_COUNT: AtomicUsize = AtomicUsize::new(0);
/// The floating player: 0 without one, 1 put away, 2 out.
static PLAYER: AtomicU8 = AtomicU8::new(0);
pub(super) static EVENTS: OnceLock<async_channel::Sender<TrayEvent>> = OnceLock::new();

pub(crate) fn send(event: TrayEvent) {
    if let Some(tx) = EVENTS.get() {
        tx.try_send(event).log_err();
    }
}

/// Tell the menu how many files are on the ledge (it leaves out "Show ledge" at zero).
pub fn set_ledge_count(count: usize) {
    LEDGE_COUNT.store(count, Ordering::Relaxed);
}

/// Tell the menu how many files are in the stash (it leaves out "Show stash" at zero).
pub fn set_stash_count(count: usize) {
    STASH_COUNT.store(count, Ordering::Relaxed);
}

/// Tell the menu whether the floating player is out (it offers to show it or hide it).
pub fn set_player_out(out: bool) {
    PLAYER.store(1 + u8::from(out), Ordering::Relaxed);
}

pub(super) fn player() -> Option<bool> {
    match PLAYER.load(Ordering::Relaxed) {
        0 => None,
        state => Some(state == 2),
    }
}

pub(super) fn ledge_count() -> usize {
    LEDGE_COUNT.load(Ordering::Relaxed)
}

pub(crate) fn stash_count() -> usize {
    STASH_COUNT.load(Ordering::Relaxed)
}
