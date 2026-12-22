//! Finding the pointer on Wayland, which tells an app where it is only over the app's own
//! surfaces: unseen surfaces over the whole display are put up until the compositor says the
//! pointer entered one, and are gone again at once.

use std::sync::{Mutex, MutexGuard, mpsc};
use std::time::Duration;

use gpui::{Pixels, Point, point, px};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_pointer::{self, WlPointer};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, delegate_noop};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1,
};

use super::hold;
use super::toplevels::{self, Session, State};
use crate::log::{LogErr, log};

/// How long the compositor has to answer: the pointer may be on another display.
const PATIENCE: Duration = Duration::from_millis(250);

type Found = mpsc::Sender<(f64, f64)>;

/// The surfaces that are up, and who waits to hear of the pointer.
static ASKED: Mutex<Option<([WlSurface; 2], Found)>> = Mutex::new(None);

fn asked() -> MutexGuard<'static, Option<([WlSurface; 2], Found)>> {
    ASKED.lock().unwrap_or_else(|err| err.into_inner())
}

/// What a surface is given once the compositor has said how large the display is.
#[derive(Clone)]
pub(super) struct Cover {
    surface: WlSurface,
    viewport: WpViewport,
    buffer: WlBuffer,
}

/// Where the pointer is, logical, from the top left of the display the compositor opens windows
/// on. Waits for the compositor: not for the UI thread.
pub fn locate() -> Option<Point<Pixels>> {
    let session = toplevels::session()?;
    let viewporter = session.viewporter.as_ref()?;
    let buffer = hold::pixel(session).log_err()?;
    // Two, since Sway looks for what is under the pointer as a surface appears, a moment before it
    // counts that surface itself: the second has it find the first.
    let covers = [(); 2].map(|()| put_up(session, viewporter, &buffer));
    let (found, finding) = mpsc::channel();
    *asked() = Some((covers.each_ref().map(|(_, up)| up.surface.clone()), found));
    for (_, cover) in &covers {
        cover.surface.commit();
    }
    session.flush();
    let at = finding.recv_timeout(PATIENCE);
    *asked() = None;
    for (layer, cover) in covers {
        cover.viewport.destroy();
        layer.destroy();
        cover.surface.destroy();
    }
    buffer.destroy();
    session.flush();
    match at {
        Ok((x, y)) => Some(point(px(x as f32), px(y as f32))),
        Err(_) => {
            log("the pointer wasn't found on this display");
            None
        }
    }
}

fn put_up(
    session: &Session,
    viewporter: &WpViewporter,
    buffer: &WlBuffer,
) -> (ZwlrLayerSurfaceV1, Cover) {
    let queue = &session.queue;
    let surface = session.compositor.create_surface(queue, ());
    let cover = Cover {
        viewport: viewporter.get_viewport(&surface, queue, ()),
        surface,
        buffer: buffer.clone(),
    };
    let layer = session.layer_shell.get_layer_surface(
        &cover.surface,
        None,
        Layer::Overlay,
        "breve-pointer".into(),
        queue,
        cover.clone(),
    );
    layer.set_anchor(Anchor::all());
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    (layer, cover)
}

impl Dispatch<ZwlrLayerSurfaceV1, Cover> for State {
    fn event(
        _: &mut Self,
        layer: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        cover: &Cover,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_layer_surface_v1::Event::Configure {
            serial,
            width,
            height,
        } = event
            && cover.viewport.is_alive()
        {
            layer.ack_configure(serial);
            (cover.viewport).set_destination(width.max(1) as i32, height.max(1) as i32);
            cover.surface.attach(Some(&cover.buffer), 0, 0);
            cover.surface.commit();
        }
    }
}

impl Dispatch<WlPointer, ()> for State {
    fn event(
        _: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_pointer::Event::Enter {
            surface,
            surface_x,
            surface_y,
            ..
        } = event
            && let Some((_, found)) = asked().take_if(|(up, _)| up.contains(&surface))
        {
            found.send((surface_x, surface_y)).log_err();
        }
    }
}

delegate_noop!(State: WpViewporter);
delegate_noop!(State: WpViewport);
