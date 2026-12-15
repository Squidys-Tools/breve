//! The volume and lock keys, for the HUD. Not heard on Linux yet.

use model::hud::Lock;

pub fn take_volume(_on: bool) {}

pub fn on_lock(_report: impl Fn(Lock) + Send + Sync + 'static) {}

pub fn watch_locks(_on: bool) {}
