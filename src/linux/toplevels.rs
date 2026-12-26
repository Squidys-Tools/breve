//! The other apps' windows, on a Wayland connection and thread of breve's own: whether the one in
//! front is fullscreen, and the window switcher's list. The compositor tells of each change, so
//! nothing polls. Sway, Hyprland, niri, river, labwc and COSMIC list them one way ([`wlr`]) and
//! KDE another ([`plasma`]); GNOME doesn't, and there no window is known. Which display a window is
//! on isn't asked: Sway leaves a window's outputs stale when it moves, and gives every output the
//! same position.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};

use wayland_client::globals::{BindError, GlobalList, GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer::WlBuffer,
    wl_compositor::WlCompositor,
    wl_keyboard::{KeyState, WlKeyboard},
    wl_pointer::WlPointer,
    wl_region::WlRegion,
    wl_registry::{self, WlRegistry},
    wl_seat::{self, WlSeat},
    wl_shm::WlShm,
    wl_shm_pool::WlShmPool,
    wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;
use wayland_protocols_plasma::plasma_window_management::client::org_kde_plasma_window_management::OrgKdePlasmaWindowManagement;
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::ZwlrForeignToplevelHandleV1,
    zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1,
};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::ZwlrLayerShellV1;

use super::apps;
use super::hold::Owner;
use crate::log::{LogErr, log};
use gpui_glass::window_pictures::Names;
use model::switcher::Recent;

mod names;
mod plasma;
mod wlr;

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
    /// A panel, or a window that asked to be left out of a switcher.
    skipped: bool,
    handle: Handle,
}

/// What a window is asked things through.
#[derive(PartialEq)]
enum Handle {
    Wlr(ZwlrForeignToplevelHandleV1),
    Plasma(plasma::Window),
}

impl Toplevel {
    /// A window the compositor has just told of, whose particulars are to come.
    fn new(handle: Handle) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            icon: None,
            title: String::new(),
            app_id: String::new(),
            minimized: false,
            in_front: false,
            skipped: false,
            handle,
        }
    }

    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    pub fn title(&self) -> &str {
        if self.title.is_empty() {
            &self.app_id
        } else {
            &self.title
        }
    }
}

/// What holding the keyboard, finding the pointer and switching windows need of the connection, to
/// ask things of it from other threads.
pub(super) struct Session {
    connection: Connection,
    pub queue: QueueHandle<State>,
    pub compositor: WlCompositor,
    pub shm: WlShm,
    pub layer_shell: ZwlrLayerShellV1,
    pub viewporter: Option<WpViewporter>,
    /// Pressing keys on KDE. Only for a program whose desktop file asks for it.
    fake_input: Option<OrgKdeKwinFakeInput>,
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
            viewporter: globals.bind(queue, 1..=1, ()).ok(),
            // Version 4 added keys.
            fake_input: globals.bind(queue, 4..=4, ()).ok(),
            seat: globals.bind(queue, 3..=5, ())?,
        })
    }

    /// Whether [`Session::press`] can.
    pub fn presses(&self) -> bool {
        self.fake_input.is_some()
    }

    /// Press the key with this evdev code and let it go, as a keyboard would.
    pub fn press(&self, code: u32) {
        if let Some(input) = &self.fake_input {
            for state in [KeyState::Pressed, KeyState::Released] {
                input.keyboard_key(code, state.into());
            }
        }
    }

    pub fn flush(&self) {
        self.connection.flush().log_err();
    }

    /// Not from the connection's own thread, which it would wait for.
    pub fn settle(&self) {
        self.connection.roundtrip().log_err();
    }
}

/// As [`session`], once the compositor has said what it has. Never returns where there is no layer
/// shell: for a thread of its own.
pub(super) fn wait_for_session() -> &'static Session {
    SESSION.wait()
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

/// Each window to switch to, most recently in front first.
pub(super) fn list<T>(each: impl Fn(&Toplevel) -> T) -> Vec<T> {
    (known().iter().filter(|window| !window.skipped))
        .map(each)
        .collect()
}

/// What each window in `ids` is called where its picture is asked for, for those it has a name in:
/// KDE's own id, else the one `ext-foreign-toplevel-list` gives it, which
/// `wlr-foreign-toplevel-management` doesn't.
pub(super) fn identifiers(ids: &[usize]) -> Names<Vec<(usize, String)>> {
    let mut wlr: Vec<(usize, (String, String))> = Vec::new();
    let mut plasma: Vec<(usize, String)> = Vec::new();
    for window in known().iter() {
        match &window.handle {
            Handle::Wlr(_) => {
                wlr.push((window.id, (window.app_id.clone(), window.title.clone())));
            }
            Handle::Plasma(its) => plasma.push((window.id, its.uuid.clone())),
        }
    }
    let ours = |mut found: Vec<(usize, String)>| {
        found.retain(|(id, _)| ids.contains(id));
        found
    };
    if plasma.is_empty() {
        // As they came, which ids are given in.
        wlr.sort_unstable_by_key(|(id, _)| *id);
        Names::Toplevels(ours(names::identify(wlr)))
    } else {
        Names::KWin(ours(plasma))
    }
}

/// Bring window `id` to the front, with the keyboard.
pub(super) fn activate(id: usize) {
    ask(id, |window, session| match &window.handle {
        Handle::Wlr(handle) => {
            if window.minimized {
                handle.unset_minimized();
            }
            handle.activate(&session.seat);
        }
        Handle::Plasma(window) => window.activate(),
    });
}

/// As [`activate`], for the window KWin calls `uuid`.
pub(super) fn activate_uuid(uuid: &str) {
    let id = (known().iter())
        .find(|window| match &window.handle {
            Handle::Plasma(window) => window.uuid == uuid,
            Handle::Wlr(_) => false,
        })
        .map(|window| window.id);
    if let Some(id) = id {
        activate(id);
    }
}

/// Ask window `id` to close, as its close button does.
pub fn close(id: usize) {
    ask(id, |window, _| match &window.handle {
        Handle::Wlr(handle) => handle.close(),
        Handle::Plasma(window) => window.close(),
    });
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
    let wlr: Result<ZwlrForeignToplevelManagerV1, _> = globals.bind(&queue.handle(), 2..=3, ());
    // Version 13 names windows by the id their pictures go by. Before Plasma 6.8 it is only for a
    // program whose desktop file asks for it (packaging/linux/breve.desktop).
    let plasma: Result<OrgKdePlasmaWindowManagement, _> =
        globals.bind(&queue.handle(), 13..=18, ());
    let lists = wlr.is_ok() || plasma.is_ok();
    LISTS.store(lists, Ordering::Relaxed);
    if !lists {
        log(
            "the compositor doesn't list windows: no window switcher, and fullscreen apps aren't noticed",
        );
    }
    // Kept alive by the connection.
    let _names: Option<ExtForeignToplevelListV1> = globals.bind(&queue.handle(), 1..=1, ()).ok();
    if let Some(session) = Session::bind(&connection, &globals, &queue.handle()).log_err() {
        if let Some(input) = &session.fake_input {
            input.authenticate("Breve".into(), "arranging windows with Caps Lock".into());
        }
        SESSION.get_or_init(|| session);
    }
    let mut state = State::default();
    while queue.blocking_dispatch(&mut state).log_err().is_some() {}
    known().clear();
    names::clear();
}

/// The seat's keyboard and pointer, which hear only what a surface of this connection is given, and
/// what the one that has the keyboard now is for.
#[derive(Default)]
pub(super) struct State {
    keyboard: Option<WlKeyboard>,
    pointer: Option<WlPointer>,
    pub focus: Option<Owner>,
}

/// Change what is known of the window `handle` is of.
fn change(handle: &Handle, change: impl FnOnce(&mut Toplevel)) {
    if let Some(window) = known().iter_mut().find(|window| window.handle == *handle) {
        change(window);
    }
}

fn name_app(handle: &Handle, app_id: String) {
    // Looked up before the list is locked, since it reads files.
    let icon = icon(&app_id);
    change(handle, |window| {
        window.app_id = app_id;
        window.icon = icon;
    });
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
        if !capabilities.contains(wl_seat::Capability::Pointer) {
            if let Some(pointer) = state.pointer.take() {
                pointer.release();
            }
        } else if state.pointer.is_none() {
            state.pointer = Some(seat.get_pointer(queue, ()));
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
delegate_noop!(State: OrgKdeKwinFakeInput);
delegate_noop!(State: WlShmPool);
delegate_noop!(State: ZwlrLayerShellV1);
delegate_noop!(State: ignore WlShm);
delegate_noop!(State: ignore WlBuffer);
delegate_noop!(State: ignore WlSurface);
