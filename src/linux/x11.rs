//! X11, for desktops whose Wayland has no `wlr-layer-shell` (GNOME), through XWayland, and for
//! X sessions. GPUI makes each of breve's windows override-redirect there, so no window manager
//! places, decorates or focuses it; that leaves placing and shaping them to breve, over an X
//! connection of its own, since GPUI moves no window and cuts no input region on X11.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{Application, GraphicalEnvironment, WindowingRequest};
use model::float::Rect;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection as WaylandConnection, Dispatch, QueueHandle};
use x11rb::connection::Connection;
use x11rb::protocol::shape::{self, SK, SO};
use x11rb::protocol::xproto::{
    AtomEnum, ClipOrdering, ConfigureWindowAux, ConnectionExt, InputFocus, Rectangle, StackMode,
};
use x11rb::rust_connection::RustConnection;

use crate::log::{LogErr, log};

static ON: AtomicBool = AtomicBool::new(false);
static CONNECTION: OnceLock<Option<RustConnection>> = OnceLock::new();

/// Start GPUI on X11 when Wayland can't hang the island (`BREVE_X11` forces it), or when there
/// is no Wayland at all.
pub fn windowing(app: Application, forced: bool) -> Application {
    let mut environment = GraphicalEnvironment::detect();
    let has_x = environment
        .x11_display
        .as_ref()
        .is_some_and(|d| !d.is_empty());
    let has_wayland = (environment.wayland_display.as_ref()).is_some_and(|d| !d.is_empty());
    if !has_x {
        return app;
    }
    if has_wayland && !forced && has_layer_shell() {
        return app;
    }
    ON.store(true, Ordering::Relaxed);
    if !has_wayland {
        return app;
    }
    log("no wlr-layer-shell: running on X11 through XWayland");
    environment.wayland_display = None;
    app.with_windowing(WindowingRequest::Windowed(environment))
}

/// Whether breve's windows are X11 windows.
pub(super) fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

struct Registry;

impl Dispatch<WlRegistry, GlobalListContents> for Registry {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &WaylandConnection,
        _: &QueueHandle<Self>,
    ) {
    }
}

fn has_layer_shell() -> bool {
    let Some(connection) = WaylandConnection::connect_to_env().log_err() else {
        return false;
    };
    let Some((globals, _)) = registry_queue_init::<Registry>(&connection).log_err() else {
        return false;
    };
    globals.contents().with_list(|list| {
        list.iter()
            .any(|global| global.interface == "zwlr_layer_shell_v1")
    })
}

pub(super) fn connection() -> Option<&'static RustConnection> {
    CONNECTION
        .get_or_init(|| RustConnection::connect(None).log_err().map(|(c, _)| c))
        .as_ref()
}

/// Put `window` at `x`, `y` (physical) above the other windows.
pub(super) fn place(window: u32, x: i32, y: i32, raise: bool) {
    let Some(connection) = connection() else {
        return;
    };
    let mut change = ConfigureWindowAux::new().x(x).y(y);
    if raise {
        change = change.stack_mode(StackMode::ABOVE);
    }
    connection
        .configure_window(window, &change)
        .map(|_| ())
        .and_then(|()| connection.flush())
        .log_err();
}

/// Where the pointer is, in physical pixels from the root's top left.
pub(super) fn pointer() -> Option<(i32, i32)> {
    let connection = connection()?;
    let root = connection.setup().roots.first()?.root;
    let reply = (connection.query_pointer(root).log_err()?.reply()).log_err()?;
    Some((i32::from(reply.root_x), i32::from(reply.root_y)))
}

/// Where `window`, a child of the root, is.
pub(super) fn rect(window: u32) -> Option<Rect> {
    let reply = (connection()?.get_geometry(window).log_err()?.reply()).log_err()?;
    let (left, top) = (i32::from(reply.x), i32::from(reply.y));
    Some(Rect {
        left,
        top,
        right: left + i32::from(reply.width),
        bottom: top + i32::from(reply.height),
    })
}

/// Take `window` off the screen, or put it back as it was.
pub(super) fn set_visible(window: u32, visible: bool) {
    let Some(connection) = connection() else {
        return;
    };
    let sent = if visible {
        connection.map_window(window)
    } else {
        connection.unmap_window(window)
    };
    sent.map(|_| ()).and_then(|()| connection.flush()).log_err();
}

/// Let only `region` (physical rectangles; `None` is the whole window) take the pointer.
pub(super) fn set_input(window: u32, region: Option<&[(i32, i32, i32, i32)]>) {
    let Some(connection) = connection() else {
        return;
    };
    let sent = match region {
        None => shape::mask(connection, SO::SET, SK::INPUT, window, 0, 0, x11rb::NONE).map(|_| ()),
        Some(region) => {
            let rectangles: Vec<Rectangle> = region
                .iter()
                .map(|&(x, y, width, height)| Rectangle {
                    x: clamp(x),
                    y: clamp(y),
                    width: clamp(width.max(0)).unsigned_abs(),
                    height: clamp(height.max(0)).unsigned_abs(),
                })
                .collect();
            shape::rectangles(
                connection,
                SO::SET,
                SK::INPUT,
                ClipOrdering::UNSORTED,
                window,
                0,
                0,
                &rectangles,
            )
            .map(|_| ())
        }
    };
    sent.and_then(|()| connection.flush()).log_err();
}

/// Give `window` the keyboard. A window manager never focuses an override-redirect window, so
/// one that takes typing (a palette, a menu) asks the server itself.
pub(super) fn focus(window: u32) {
    let Some(connection) = connection() else {
        return;
    };
    connection
        .set_input_focus(InputFocus::PARENT, window, x11rb::CURRENT_TIME)
        .map(|_| ())
        .and_then(|()| connection.flush())
        .log_err();
}

/// Give the keyboard back to `previous`, what [`focused`] answered before breve took it. While a
/// Wayland app is in front that is a stand-in of the compositor's, and focusing it leaves the app
/// without the keyboard; as breve's window goes, Mutter focuses the front window by itself.
pub(super) fn give_back(previous: u32) {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty());
    let app = |connection| !stand_in(connection, previous).log_err().unwrap_or(false);
    if !wayland || connection().is_some_and(app) {
        focus(previous);
    }
}

/// Whether `window` is no app's: on the root itself, and not one the window manager manages.
fn stand_in(connection: &RustConnection, window: u32) -> Result<bool, Box<dyn std::error::Error>> {
    let tree = connection.query_tree(window)?.reply()?;
    let state = connection.intern_atom(false, b"WM_STATE")?.reply()?.atom;
    let managed = connection
        .get_property(false, window, state, AtomEnum::ANY, 0, 1)?
        .reply()?;
    Ok(tree.parent == tree.root && managed.type_ == x11rb::NONE)
}

/// Whether the active window (`_NET_ACTIVE_WINDOW`) is fullscreen with its centre in `area`
/// (physical).
pub(super) fn fullscreen_over(area: Rect) -> bool {
    connection()
        .and_then(|connection| active_fullscreen(connection).log_err().flatten())
        .is_some_and(|(x, y)| x >= area.left && x < area.right && y >= area.top && y < area.bottom)
}

/// The centre of the active window, if it is fullscreen.
fn active_fullscreen(
    connection: &RustConnection,
) -> Result<Option<(i32, i32)>, Box<dyn std::error::Error>> {
    let atom = |name: &str| -> Result<u32, Box<dyn std::error::Error>> {
        Ok(connection
            .intern_atom(false, name.as_bytes())?
            .reply()?
            .atom)
    };
    let root = match connection.setup().roots.first() {
        Some(screen) => screen.root,
        None => return Ok(None),
    };
    let property =
        |window, name: u32, kind: AtomEnum| -> Result<Vec<u32>, Box<dyn std::error::Error>> {
            let reply = connection
                .get_property(false, window, name, kind, 0, 64)?
                .reply()?;
            Ok(reply.value32().map(Iterator::collect).unwrap_or_default())
        };
    let active = property(root, atom("_NET_ACTIVE_WINDOW")?, AtomEnum::WINDOW)?;
    let Some(&window) = active.first().filter(|&&window| window != 0) else {
        return Ok(None);
    };
    let states = property(window, atom("_NET_WM_STATE")?, AtomEnum::ATOM)?;
    if !states.contains(&atom("_NET_WM_STATE_FULLSCREEN")?) {
        return Ok(None);
    }
    let geometry = connection.get_geometry(window)?.reply()?;
    let corner = connection
        .translate_coordinates(window, root, 0, 0)?
        .reply()?;
    Ok(Some((
        i32::from(corner.dst_x) + i32::from(geometry.width) / 2,
        i32::from(corner.dst_y) + i32::from(geometry.height) / 2,
    )))
}

/// The window with the keyboard now, 0 when none can be read.
pub(super) fn focused() -> u32 {
    connection()
        .and_then(|connection| connection.get_input_focus().ok())
        .and_then(|cookie| cookie.reply().log_err())
        .map_or(0, |reply| reply.focus)
}

fn clamp(value: i32) -> i16 {
    value.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
}
