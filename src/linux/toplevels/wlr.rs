//! The windows through `wlr-foreign-toplevel-management`.

use wayland_client::{Connection, Dispatch, QueueHandle, event_created_child};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self as handle, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self as manager, ZwlrForeignToplevelManagerV1},
};

use super::{Handle, State, Toplevel, change, known, name_app};

/// Whether a `state` array (native-endian `u32`s) has `wanted`.
fn has(states: &[u8], wanted: handle::State) -> bool {
    (states.as_chunks::<4>().0.iter()).any(|&value| u32::from_ne_bytes(value) == wanted as u32)
}

fn in_front(states: &[u8]) -> bool {
    has(states, handle::State::Activated) && has(states, handle::State::Fullscreen)
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for State {
    fn event(
        _: &mut Self,
        proxy: &ZwlrForeignToplevelHandleV1,
        event: handle::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let this = Handle::Wlr(proxy.clone());
        match event {
            handle::Event::Title { title } => change(&this, |window| window.title = title),
            handle::Event::AppId { app_id } => name_app(&this, app_id),
            handle::Event::State { state: states } => {
                change(&this, |window| {
                    window.in_front = in_front(&states);
                    window.minimized = has(&states, handle::State::Minimized);
                });
                if has(&states, handle::State::Activated) {
                    known().raise(|window| window.handle == this);
                }
            }
            handle::Event::Closed => {
                known().closed(|window| window.handle == this);
                proxy.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        event: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let manager::Event::Toplevel { toplevel } = event {
            known().opened(Toplevel::new(Handle::Wlr(toplevel)));
        }
    }

    event_created_child!(State, ZwlrForeignToplevelManagerV1, [
        manager::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ())
    ]);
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
