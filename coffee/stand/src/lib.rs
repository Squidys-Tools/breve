//! A stand-in system with made-up music, files and weather. Nothing here reaches a computer.

mod apps;
mod host;
mod work;

pub use host::{Stand, keys, settle_in, wallpaper};
