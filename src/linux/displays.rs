//! The displays changing. GPUI hears them on Linux; nothing extra yet.

pub fn changes() -> async_channel::Receiver<()> {
    async_channel::bounded(1).1
}

pub fn primary_top_center() -> Option<((i32, i32), f32)> {
    None
}

pub use super::window::all_displays as all;
