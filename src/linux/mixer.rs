//! Each app's volume, for the audio kit. PipeWire isn't asked yet.

#![expect(dead_code, reason = "not made on Linux yet; shared code matches on it")]

use std::sync::Arc;

use gpui::RenderImage;
use model::mixer::Session;

pub enum Event {
    Added(Session, Option<Arc<RenderImage>>),
    Changed {
        id: String,
        volume: f32,
        muted: bool,
    },
    Gone(String),
}

pub struct Watch;

impl Watch {
    pub fn start(_events: async_channel::Sender<Event>) -> Self {
        Watch
    }

    pub fn set(&self, _app: &str, _volume: f32, _muted: bool) {}

    pub fn refresh(&self) {}
}
