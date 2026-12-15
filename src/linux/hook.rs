//! The global mouse hook. Wayland has none; the top edge and the jiggle need another way in.

#![expect(dead_code, reason = "not made on Linux yet; shared code matches on it")]

use model::edge::EdgeZone;
use model::jiggle::JiggleConfig;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookEvent {
    Jiggle,
    ButtonUp,
    Edge { at_edge: bool, pressed: bool },
}

pub fn set_edge(_zone: EdgeZone) {}

/// A channel that is already closed: nothing reports yet.
pub fn spawn_mouse_hook(
    _config: JiggleConfig,
    _edge: Option<EdgeZone>,
) -> async_channel::Receiver<HookEvent> {
    async_channel::bounded(1).1
}
