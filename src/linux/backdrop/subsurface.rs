//! A Wayland subsurface under the island, for the lens to draw on. It must be made on GPUI's own
//! connection, as a subsurface's parent has to be on the same one, so it shares GPUI's display
//! through libwayland, on a queue of its own that is never read: it asks for no events.

use std::ffi::c_void;
use std::ptr::NonNull;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle, WindowHandle,
};
use wayland_backend::client::{Backend, ObjectId};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_compositor::WlCompositor, wl_region::WlRegion, wl_registry::WlRegistry,
    wl_subcompositor::WlSubcompositor, wl_subsurface::WlSubsurface, wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop};

use crate::log::LogErr;

pub(super) struct Subsurface {
    connection: Connection,
    _queue: EventQueue<Quiet>,
    surface: WlSurface,
    subsurface: WlSubsurface,
    display: NonNull<c_void>,
    scale: i32,
}

impl Subsurface {
    /// A surface under `parent`, on GPUI's `display`, that takes no input. Its content moves and
    /// shows on its own commits, not the island's.
    pub(super) fn new(display: NonNull<c_void>, parent: NonNull<c_void>) -> Option<Self> {
        // SAFETY: GPUI's `wl_display`, which outlives every window of the app.
        let backend = unsafe { Backend::from_foreign_display(display.as_ptr().cast()) };
        let connection = Connection::from_backend(backend);
        let (globals, queue) = registry_queue_init::<Quiet>(&connection).log_err()?;
        let handle = queue.handle();
        let compositor: WlCompositor = globals.bind(&handle, 1..=4, ()).log_err()?;
        let subcompositor: WlSubcompositor = globals.bind(&handle, 1..=1, ()).log_err()?;
        // SAFETY: the island's live `wl_surface`, from GPUI's window handle.
        let id = unsafe { ObjectId::from_ptr(WlSurface::interface(), parent.as_ptr().cast()) }
            .log_err()?;
        let parent = WlSurface::from_id(&connection, id).log_err()?;
        let surface = compositor.create_surface(&handle, ());
        let subsurface = subcompositor.get_subsurface(&surface, &parent, &handle, ());
        subsurface.place_below(&parent);
        // Synchronised: a lens drawn for a new size shows with the island's buffer of that size.
        subsurface.set_sync();
        let region = compositor.create_region(&handle, ());
        surface.set_input_region(Some(&region));
        region.destroy();
        surface.commit();
        connection.flush().log_err()?;
        Some(Self {
            connection,
            _queue: queue,
            surface,
            subsurface,
            display,
            scale: 1,
        })
    }

    /// The raw handles the lens's painter draws through.
    pub(super) fn target(&self) -> Option<Target> {
        Some(Target {
            display: self.display,
            surface: NonNull::new(self.surface.id().as_ptr().cast())?,
        })
    }

    /// Draw at `scale` buffer pixels a point; applied with the painter's next frame.
    pub(super) fn set_scale(&mut self, scale: i32) {
        if self.scale != scale {
            self.scale = scale;
            self.surface.set_buffer_scale(scale);
            self.connection.flush().log_err();
        }
    }
}

impl Drop for Subsurface {
    fn drop(&mut self) {
        self.subsurface.destroy();
        self.surface.destroy();
        self.connection.flush().log_err();
    }
}

/// A subsurface's handles, as wgpu takes them.
pub(super) struct Target {
    display: NonNull<c_void>,
    surface: NonNull<c_void>,
}

// SAFETY: libwayland proxies may be used from any thread; wgpu only presents to them.
unsafe impl Send for Target {}
// SAFETY: as above.
unsafe impl Sync for Target {}

impl HasWindowHandle for Target {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let raw = RawWindowHandle::Wayland(WaylandWindowHandle::new(self.surface));
        // SAFETY: the subsurface outlives its painter, which is dropped first.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

impl HasDisplayHandle for Target {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        let raw = RawDisplayHandle::Wayland(WaylandDisplayHandle::new(self.display));
        // SAFETY: GPUI's display lives as long as the app.
        Ok(unsafe { DisplayHandle::borrow_raw(raw) })
    }
}

/// The subsurface's queue: nothing on it is read.
pub(super) struct Quiet;

delegate_noop!(Quiet: WlCompositor);
delegate_noop!(Quiet: WlSubcompositor);
delegate_noop!(Quiet: WlSubsurface);
delegate_noop!(Quiet: WlRegion);
delegate_noop!(Quiet: ignore WlSurface);

impl Dispatch<WlRegistry, GlobalListContents> for Quiet {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
