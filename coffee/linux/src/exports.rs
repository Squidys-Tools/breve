//! What Coffee is told, by the names its browser half exports for a page to call.

use crate::editor::Holds;

mod raw {
    unsafe extern "C" {
        pub safe fn coffee_frame(now: f64);
        pub safe fn coffee_resize(width: f32, height: f32, scale: f32);
        pub safe fn coffee_pointer(
            kind: u32,
            x: f32,
            y: f32,
            button: u32,
            clicks: u32,
            modifiers: u32,
        );
        pub safe fn coffee_wheel(x: f32, y: f32, dx: f32, dy: f32, modifiers: u32);
        pub safe fn coffee_focus(active: u32);
        pub safe fn coffee_key(down: u32, repeat: u32, modifiers: u32, length: u32) -> u32;
        pub safe fn coffee_edit(length: u32, start: u32, end: u32, backward: u32, composing: u32);
        pub safe fn coffee_timer(token: u32);
        pub safe fn coffee_buffer(length: u32) -> *mut u8;
    }
}

pub use raw::{
    coffee_frame as frame, coffee_resize as resize, coffee_timer as timer, coffee_wheel as wheel,
};

/// What a pointer did, in the numbers Coffee gives them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Pointer {
    Move = 0,
    Down = 1,
    Up = 2,
    Exit = 3,
}

pub fn pointer(kind: Pointer, at: (f32, f32), button: u32, clicks: u32, modifiers: u32) {
    raw::coffee_pointer(kind as u32, at.0, at.1, button, clicks, modifiers);
}

pub fn focus(active: bool) {
    raw::coffee_focus(u32::from(active));
}

/// A key by its name on a page. Says whether breve took it.
pub fn key(name: &str, down: bool, repeat: bool, modifiers: u32) -> bool {
    let length = send(name);
    raw::coffee_key(u32::from(down), u32::from(repeat), modifiers, length) != 0
}

/// The focused field holds this now.
pub fn edit(holds: &Holds) {
    let length = send(&holds.text);
    raw::coffee_edit(length, holds.start, holds.end, u32::from(holds.backward), 0);
}

/// Leave `text` where Coffee reads it from, as the next call says how much of it there is.
fn send(text: &str) -> u32 {
    let length = text.len() as u32;
    let to = raw::coffee_buffer(length);
    // SAFETY: `coffee_buffer` gives the start of at least `length` bytes that stay where they are until it is called
    // again, and nothing else runs on this thread meanwhile.
    unsafe { std::ptr::copy_nonoverlapping(text.as_ptr(), to, text.len()) };
    length
}
