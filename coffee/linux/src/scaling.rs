//! How many of the screen's pixels one of breve's is, as the compositor wishes it: 1.25 as well as 2.

use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::reexports::protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use smithay_client_toolkit::reexports::protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::{Event as Wished, WpFractionalScaleV1};
use smithay_client_toolkit::reexports::protocols::wp::viewporter::client::wp_viewport::WpViewport;
use smithay_client_toolkit::reexports::protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use wayland_client::globals::GlobalList;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Proxy, QueueHandle};

use crate::window::Window;

/// What the objects here belong to.
pub struct Scaled;

/// A compositor without both of these has whole scales only.
pub struct Scaling {
    viewport: WpViewport,
    wishes: WpFractionalScaleV1,
}

impl Drop for Scaling {
    fn drop(&mut self) {
        self.viewport.destroy();
        self.wishes.destroy();
    }
}

impl Scaling {
    pub fn new(
        globals: &GlobalList,
        queue: &QueueHandle<Window>,
        surface: &WlSurface,
    ) -> Option<Self> {
        let viewporter: WpViewporter = globals.bind(queue, 1..=1, Scaled).ok()?;
        let manager: WpFractionalScaleManagerV1 = globals.bind(queue, 1..=1, Scaled).ok()?;
        Some(Self {
            viewport: viewporter.get_viewport(surface, queue, Scaled),
            wishes: manager.get_fractional_scale(surface, queue, Scaled),
        })
    }

    /// However many pixels are drawn, show them this large.
    pub fn show_at(&self, size: (f32, f32)) {
        self.viewport.set_destination(size.0 as i32, size.1 as i32);
    }
}

impl Dispatch2<WpViewporter, Window> for Scaled {
    fn event(
        &self,
        _: &mut Window,
        _: &WpViewporter,
        _: <WpViewporter as Proxy>::Event,
        _: &Connection,
        _: &QueueHandle<Window>,
    ) {
    }
}

impl Dispatch2<WpFractionalScaleManagerV1, Window> for Scaled {
    fn event(
        &self,
        _: &mut Window,
        _: &WpFractionalScaleManagerV1,
        _: <WpFractionalScaleManagerV1 as Proxy>::Event,
        _: &Connection,
        _: &QueueHandle<Window>,
    ) {
    }
}

impl Dispatch2<WpViewport, Window> for Scaled {
    fn event(
        &self,
        _: &mut Window,
        _: &WpViewport,
        _: <WpViewport as Proxy>::Event,
        _: &Connection,
        _: &QueueHandle<Window>,
    ) {
    }
}

impl Dispatch2<WpFractionalScaleV1, Window> for Scaled {
    fn event(
        &self,
        window: &mut Window,
        _: &WpFractionalScaleV1,
        event: Wished,
        _: &Connection,
        _: &QueueHandle<Window>,
    ) {
        if let Wished::PreferredScale { scale } = event {
            window.scale_to(scale as f32 / 120.0);
        }
    }
}
