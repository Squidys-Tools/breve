//! The mouse hook's events. Wayland has no global hook: the folded island keeps its top row
//! to catch the pointer, and reports the top edge itself (`window::note_edge`).

use std::sync::OnceLock;

use crate::log::LogErr;
use model::edge::EdgeZone;
use model::jiggle::JiggleConfig;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    dead_code,
    reason = "Wayland reports no jiggle or button release; shared code matches on them"
)]
pub enum HookEvent {
    Jiggle,
    ButtonUp,
    Edge { at_edge: bool, pressed: bool },
}

static EVENTS: OnceLock<async_channel::Sender<HookEvent>> = OnceLock::new();

/// The edge is wherever the island's surface is: nothing to move.
pub fn set_edge(_zone: EdgeZone) {}

/// No drag is refused here, so none needs telling from the next.
pub fn press() -> u32 {
    0
}

/// Nothing listens to the mouse over other windows here, so there is nothing to stop.
pub fn pause_gestures(_paused: bool) {}

/// The channel the island's surface reports the top edge on.
pub fn spawn_mouse_hook(
    _config: JiggleConfig,
    _edge: Option<EdgeZone>,
) -> async_channel::Receiver<HookEvent> {
    let (tx, rx) = async_channel::bounded(8);
    if EVENTS.set(tx).is_err() {
        eprintln!("breve: the mouse hook started twice");
    }
    rx
}

pub(super) fn send(event: HookEvent) {
    if let Some(events) = EVENTS.get() {
        events.try_send(event).log_err();
    }
}
