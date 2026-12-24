//! The liquid glass lens on Linux: what is behind the open notch, bent by a soft round bevel at
//! its edges, blurred, saturated and lit along its rim (docs/internals/glass.md). It is the
//! Windows lens's shader in WGSL, drawn with wgpu, plus a read of the screen to feed it.
//!
//! A crate of its own, with no GPUI and no window code, so it builds and tests without either and
//! the platform layer plugs it in: [`capture`] reads the screen as the notch opens, [`Gpu`] draws
//! the lens from that reading into an image ([`Gpu::render`]) or onto a window ([`Painter`]).
//! [`windows`] reads other apps' windows the same way, for the switcher's cards.

#![cfg(target_os = "linux")]

pub mod capture;
mod gpu;
mod kwin;
pub mod windows;

pub use self::capture::{Backend, Image};
pub use self::gpu::{Gpu, Outline, Painter, Petals, Placed, Source};

/// What can go wrong reading the screen or drawing the lens. Either way the notch falls back to a
/// tinted fill.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Capture(String),
    #[error("no way to read the screen here: {0}")]
    Unsupported(String),
    #[error("{0}")]
    Gpu(String),
}
