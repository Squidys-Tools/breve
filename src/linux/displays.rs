//! The displays changing. GPUI hears them on Linux; nothing extra yet.

pub fn changes() -> async_channel::Receiver<()> {
    async_channel::bounded(1).1
}

/// Where the notch hangs, and the scale to draw it at.
pub fn primary_top_center() -> Option<((i32, i32), f32)> {
    let (_, scale) = super::window::primary_monitor()?;
    let top_center = super::window::monitor_top_center(super::HWND::default())?;
    Some((top_center, scale))
}

pub use super::window::all_displays as all;
