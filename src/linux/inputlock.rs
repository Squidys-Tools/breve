//! Keeping keys from other apps. Wayland lets no client swallow what another app is sent; Wipedown's
//! veil takes the keyboard from all of them instead (`window::veil_kind`), so there is nothing
//! to hook here.

use std::time::Instant;

pub fn lock(_until: Instant, _escapes: async_channel::Sender<()>) {}

pub fn unlock() {}
