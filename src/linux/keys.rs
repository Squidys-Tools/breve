//! The volume and lock keys, for the HUD. Wayland gives no app the keyboard's keys: the volume
//! HUD follows the volume instead (`volume`), and the lock keys show nothing.

use std::sync::atomic::Ordering;

use model::hud::Lock;

/// The Volume HUD setting: whether a volume change shows the HUD.
pub fn take_volume(on: bool) {
    super::volume::SHOWN.store(on, Ordering::Relaxed);
}

pub fn on_lock(_report: impl Fn(Lock) + Send + Sync + 'static) {}

pub fn watch_locks(_on: bool) {}
