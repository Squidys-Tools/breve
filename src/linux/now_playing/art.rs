//! A track's art. Linux reads it with MPRIS, which isn't here yet.

#![expect(dead_code, reason = "not made on Linux yet; shared code matches on it")]

use std::sync::Arc;

use gpui::RenderImage;

#[derive(Clone)]
pub struct Art {
    pub image: Arc<RenderImage>,
    pub cover: Arc<RenderImage>,
    pub accent: Option<[u8; 3]>,
}

#[derive(Clone, Copy)]
pub struct ArtSizes {
    pub art: u32,
    pub cover: u32,
}
