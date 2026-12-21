//! Whether the app in front is fullscreen, through `wlr-foreign-toplevel-management`, on a
//! Wayland connection and thread of breve's own. The compositor tells of each change, so nothing
//! polls. Sway, Hyprland, niri, river and labwc offer it; GNOME and KDE don't, and there no app
//! reads as fullscreen. Which display the window is on isn't asked: Sway leaves a window's outputs
//! stale when it moves, and gives every output the same position.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use wayland_client::backend::ObjectId;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self as handle, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self as manager, ZwlrForeignToplevelManagerV1},
};

use crate::log::{LogErr, log};

static FULLSCREEN: AtomicBool = AtomicBool::new(false);

/// Whether the focused window is fullscreen.
pub(super) fn fullscreen() -> bool {
    FULLSCREEN.load(Ordering::Relaxed)
}

/// Start following the windows.
pub(super) fn watch() {
    let spawned = std::thread::Builder::new()
        .name("breve-toplevels".into())
        .spawn(run);
    spawned.log_err();
}

fn run() {
    let Some(connection) = Connection::connect_to_env().log_err() else {
        return;
    };
    let Some((globals, mut queue)) = registry_queue_init::<State>(&connection).log_err() else {
        return;
    };
    // Version 2 added the fullscreen state.
    let manager: Result<ZwlrForeignToplevelManagerV1, _> = globals.bind(&queue.handle(), 2..=3, ());
    if manager.is_err() {
        return log("the compositor doesn't list windows: fullscreen apps aren't noticed");
    }
    let mut state = State::default();
    while queue.blocking_dispatch(&mut state).log_err().is_some() {}
    FULLSCREEN.store(false, Ordering::Relaxed);
}

/// Each window, and whether it is focused and fullscreen.
#[derive(Default)]
struct State(HashMap<ObjectId, bool>);

impl State {
    fn publish(&self) {
        let taken = self.0.values().any(|&in_front| in_front);
        FULLSCREEN.store(taken, Ordering::Relaxed);
    }
}

/// Whether a `state` array (native-endian `u32`s) says activated and fullscreen.
fn in_front(states: &[u8]) -> bool {
    let has = |wanted: handle::State| {
        (states.as_chunks::<4>().0.iter()).any(|&value| u32::from_ne_bytes(value) == wanted as u32)
    };
    has(handle::State::Activated) && has(handle::State::Fullscreen)
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &ZwlrForeignToplevelHandleV1,
        event: handle::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            handle::Event::State { state: states } => {
                state.0.insert(proxy.id(), in_front(&states));
            }
            handle::Event::Done => state.publish(),
            handle::Event::Closed => {
                state.0.remove(&proxy.id());
                proxy.destroy();
                state.publish();
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        _: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }

    event_created_child!(State, ZwlrForeignToplevelManagerV1, [
        manager::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ())
    ]);
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_window_both_activated_and_fullscreen_is_in_front() {
        let states = |values: &[handle::State]| -> Vec<u8> {
            (values.iter())
                .flat_map(|&value| (value as u32).to_ne_bytes())
                .collect()
        };
        use handle::State::{Activated, Fullscreen, Maximized};
        assert!(in_front(&states(&[Maximized, Activated, Fullscreen])));
        assert!(!in_front(&states(&[Fullscreen])));
        assert!(!in_front(&states(&[Activated, Maximized])));
        assert!(!in_front(&[]));
    }
}
