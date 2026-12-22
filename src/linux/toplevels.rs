//! The other apps' windows, through `wlr-foreign-toplevel-management`, on a Wayland connection and
//! thread of breve's own: whether the one in front is fullscreen, and the window switcher's list.
//! The compositor tells of each change, so nothing polls. Sway, Hyprland, niri, river and labwc
//! offer it; GNOME and KDE don't, and there no window is known. Which display a window is on isn't
//! asked: Sway leaves a window's outputs stale when it moves, and gives every output the same
//! position.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};

use wayland_client::globals::{BindError, GlobalList, GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer::WlBuffer,
    wl_compositor::WlCompositor,
    wl_keyboard::WlKeyboard,
    wl_region::WlRegion,
    wl_registry::{self, WlRegistry},
    wl_seat::{self, WlSeat},
    wl_shm::WlShm,
    wl_shm_pool::WlShmPool,
    wl_surface::WlSurface,
};
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum, delegate_noop, event_created_child,
};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1;
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self as handle, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self as manager, ZwlrForeignToplevelManagerV1},
};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::ZwlrLayerShellV1;

use super::apps;
use super::hold::Owner;
use crate::log::{LogErr, log};
use model::switcher::Recent;

mod names;

/// The size app icons are looked up for, physical pixels: the switcher's, on a 2x display.
const ICON: u32 = 96;

static WINDOWS: Mutex<Recent<Toplevel>> = Mutex::new(Recent::new());
static SESSION: OnceLock<Session> = OnceLock::new();
static LISTS: AtomicBool = AtomicBool::new(false);

/// A window the compositor lists.
pub(super) struct Toplevel {
    pub id: usize,
    pub icon: Option<PathBuf>,
    title: String,
    app_id: String,
    minimized: bool,
    /// Focused and fullscreen.
    in_front: bool,
    handle: ZwlrForeignToplevelHandleV1,
}

impl Toplevel {
    pub fn title(&self) -> &str {
        if self.title.is_empty() {
            &self.app_id
        } else {
            &self.title
        }
    }
}

/// What holding the keyboard and switching windows need of the connection, to ask things of it from
/// the UI thread.
pub(super) struct Session {
    connection: Connection,
    pub queue: QueueHandle<State>,
    pub compositor: WlCompositor,
    pub shm: WlShm,
    pub layer_shell: ZwlrLayerShellV1,
    seat: WlSeat,
}

impl Session {
    fn bind(
        connection: &Connection,
        globals: &GlobalList,
        queue: &QueueHandle<State>,
    ) -> Result<Self, BindError> {
        Ok(Self {
            connection: connection.clone(),
            queue: queue.clone(),
            compositor: globals.bind(queue, 1..=4, ())?,
            shm: globals.bind(queue, 1..=1, ())?,
            layer_shell: globals.bind(queue, 1..=4, ())?,
            seat: globals.bind(queue, 3..=5, ())?,
        })
    }

    pub fn flush(&self) {
        self.connection.flush().log_err();
    }

    /// Not from the connection's own thread, which it would wait for.
    pub fn settle(&self) {
        self.connection.roundtrip().log_err();
    }
}

/// The connection, on a compositor with a layer shell.
pub(super) fn session() -> Option<&'static Session> {
    SESSION.get()
}

/// Whether the compositor lists windows, and lets the switcher hold the keyboard.
pub(super) fn lists_windows() -> bool {
    LISTS.load(Ordering::Relaxed) && session().is_some()
}

fn known() -> MutexGuard<'static, Recent<Toplevel>> {
    WINDOWS.lock().unwrap_or_else(|err| err.into_inner())
}

/// Whether the focused window is fullscreen.
pub(super) fn fullscreen() -> bool {
    known().iter().any(|window| window.in_front)
}

/// Each window, most recently in front first.
pub(super) fn list<T>(each: impl Fn(&Toplevel) -> T) -> Vec<T> {
    known().iter().map(each).collect()
}

/// The identifier `ext-foreign-toplevel-list` gives each window in `ids`, for those it has: a
/// window's picture is asked for by it, and `wlr-foreign-toplevel-management` has none.
pub(super) fn identifiers(ids: &[usize]) -> Vec<(usize, String)> {
    let mut ours: Vec<(usize, (String, String))> =
        list(|window| (window.id, (window.app_id.clone(), window.title.clone())));
    // As they came, which ids are given in.
    ours.sort_unstable_by_key(|(id, _)| *id);
    let mut found = names::identify(ours);
    found.retain(|(id, _)| ids.contains(id));
    found
}

/// Bring window `id` to the front, with the keyboard.
pub(super) fn activate(id: usize) {
    ask(id, |window, session| {
        if window.minimized {
            window.handle.unset_minimized();
        }
        window.handle.activate(&session.seat);
    });
}

/// Ask window `id` to close, as its close button does.
pub fn close(id: usize) {
    ask(id, |window, _| window.handle.close());
}

fn ask(id: usize, ask: impl Fn(&Toplevel, &Session)) {
    if let Some(session) = session()
        && let Some(window) = known().iter().find(|window| window.id == id)
    {
        ask(window, session);
        session.flush();
    }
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
    LISTS.store(manager.is_ok(), Ordering::Relaxed);
    if manager.is_err() {
        log(
            "the compositor doesn't list windows: no window switcher, and fullscreen apps aren't noticed",
        );
    }
    // Kept alive by the connection.
    let _names: Option<ExtForeignToplevelListV1> = globals.bind(&queue.handle(), 1..=1, ()).ok();
    if let Some(session) = Session::bind(&connection, &globals, &queue.handle()).log_err() {
        SESSION.get_or_init(|| session);
    }
    let mut state = State::default();
    while queue.blocking_dispatch(&mut state).log_err().is_some() {}
    known().clear();
    names::clear();
}

/// The seat's keyboard, which hears only what a surface of this connection is given, and what the
/// one that has it now is for.
#[derive(Default)]
pub(super) struct State {
    keyboard: Option<WlKeyboard>,
    pub focus: Option<Owner>,
}

/// Whether a `state` array (native-endian `u32`s) has `wanted`.
fn has(states: &[u8], wanted: handle::State) -> bool {
    (states.as_chunks::<4>().0.iter()).any(|&value| u32::from_ne_bytes(value) == wanted as u32)
}

fn in_front(states: &[u8]) -> bool {
    has(states, handle::State::Activated) && has(states, handle::State::Fullscreen)
}

/// The icon of the app with this id, by its desktop file, else by its name, else the theme's for
/// any program.
pub(super) fn icon(app_id: &str) -> Option<PathBuf> {
    let lower = app_id.to_lowercase();
    let names = [app_id, lower.as_str()];
    (names.iter())
        .find_map(|name| apps::icon_file(&format!("{name}.desktop"), ICON))
        .or_else(|| (names.iter()).find_map(|name| apps::themed_icon(name, ICON)))
        .or_else(|| apps::themed_icon("application-x-executable", ICON))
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
        let change = |change: &dyn Fn(&mut Toplevel)| {
            if let Some(window) = known().iter_mut().find(|window| window.handle == *proxy) {
                change(window);
            }
        };
        match event {
            handle::Event::Title { title } => change(&|window| window.title.clone_from(&title)),
            handle::Event::AppId { app_id } => {
                let icon = icon(&app_id);
                change(&|window| {
                    window.app_id.clone_from(&app_id);
                    window.icon.clone_from(&icon);
                });
            }
            handle::Event::State { state: states } => {
                change(&|window| {
                    window.in_front = in_front(&states);
                    window.minimized = has(&states, handle::State::Minimized);
                });
                if has(&states, handle::State::Activated) {
                    known().raise(|window| window.handle == *proxy);
                }
            }
            handle::Event::Closed => {
                known().closed(|window| window.handle == *proxy);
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
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        if let manager::Event::Toplevel { toplevel } = event {
            known().opened(Toplevel {
                id: NEXT.fetch_add(1, Ordering::Relaxed),
                icon: None,
                title: String::new(),
                app_id: String::new(),
                minimized: false,
                in_front: false,
                handle: toplevel,
            });
        }
    }

    event_created_child!(State, ZwlrForeignToplevelManagerV1, [
        manager::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ())
    ]);
}

impl Dispatch<WlSeat, ()> for State {
    fn event(
        state: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(capabilities),
        } = event
        else {
            return;
        };
        if !capabilities.contains(wl_seat::Capability::Keyboard) {
            if let Some(keyboard) = state.keyboard.take() {
                keyboard.release();
            }
        } else if state.keyboard.is_none() {
            state.keyboard = Some(seat.get_keyboard(queue, ()));
        }
    }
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

delegate_noop!(State: WlCompositor);
delegate_noop!(State: WlRegion);
delegate_noop!(State: WlShmPool);
delegate_noop!(State: ZwlrLayerShellV1);
delegate_noop!(State: ignore WlShm);
delegate_noop!(State: ignore WlBuffer);
delegate_noop!(State: ignore WlSurface);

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
