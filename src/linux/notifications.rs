//! The notifications list, for the glance. Not read on Linux yet.

#![expect(dead_code, reason = "not made on Linux yet; shared code matches on it")]

use std::collections::HashMap;
use std::sync::Arc;

use gpui::RenderImage;
use model::notifications::Notice;

pub enum Event {
    List {
        notices: Vec<Notice>,
        icons: HashMap<String, Arc<RenderImage>>,
        now: i64,
    },
    Denied,
}

pub struct Watch;

impl Watch {
    pub fn start(events: async_channel::Sender<Event>) -> Option<Self> {
        events.try_send(Event::Denied).ok()?;
        Some(Watch)
    }
}

pub fn now() -> i64 {
    0
}

pub fn banners_allowed(_app_id: &str) -> bool {
    true
}

pub fn dismiss(_id: Option<u32>) {}

pub fn open_app(_app_id: String) {}

pub fn open_settings() {}
