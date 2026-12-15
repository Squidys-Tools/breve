//! Now Playing's glue to the system's media players. MPRIS isn't watched yet: nothing plays.

use crate::now_playing::art::{Art, ArtSizes};
use model::media::Event;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Previous,
    PlayPause,
    Next,
}

#[derive(Clone)]
pub struct Update {
    pub event: Event,
    pub art: Option<Art>,
}

pub fn spawn(_art_size: ArtSizes) -> async_channel::Receiver<Update> {
    async_channel::bounded(1).1
}

pub fn press(_button: Button) {}

pub fn switch() {}
