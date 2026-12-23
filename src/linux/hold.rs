//! Holding the keyboard on Wayland, which gives keys only to the focused surface: an unseen
//! one-pixel layer surface takes them all while breve needs any, on breve's own connection
//! ([`toplevels`]). GPUI's windows can't, since they can't let go of it while they are up.

use std::fs::File;
use std::io;
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use std::sync::{Mutex, MutexGuard};

use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_keyboard::{self, WlKeyboard};
use wayland_client::protocol::wl_shm::Format;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1,
};

use super::toplevels::{self, Session, State};
use super::{arrange, escape, switcher};
use crate::log::LogErr;

/// What the keyboard is held for, and so who hears the keys. One at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Owner {
    Switcher,
    Escape,
    Arrange,
}

static HOLD: Mutex<Option<(Owner, Hold)>> = Mutex::new(None);

fn hold() -> MutexGuard<'static, Option<(Owner, Hold)>> {
    HOLD.lock().unwrap_or_else(|err| err.into_inner())
}

/// Hold the keyboard for `owner`, in place of any other.
pub(super) fn take(owner: Owner) {
    // Escape's borrow would otherwise wait for a key that now goes elsewhere.
    match owner {
        Owner::Switcher | Owner::Arrange => escape::let_go(),
        Owner::Escape => {}
    }
    if let Some(session) = toplevels::session() {
        *hold() = Hold::new(session).log_err().map(|held| (owner, held));
    }
}

/// Let go of the keyboard, if `owner` has it.
pub(super) fn give_back(owner: Owner) {
    hold().take_if(|(holder, _)| *holder == owner);
}

pub(super) fn held_by_switcher() -> bool {
    matches!(*hold(), Some((Owner::Switcher, _)))
}

/// Wait until the compositor has seen what [`give_back`] sent, so what GPUI asks for next, on a
/// connection of its own, comes after it.
pub(super) fn settle() {
    if let Some(session) = toplevels::session() {
        session.settle();
    }
}

fn owner_of(surface: &WlSurface) -> Option<Owner> {
    (hold().as_ref()).and_then(|(owner, held)| (held.surface == *surface).then_some(*owner))
}

/// The compositor took the keyboard, or the surface, away.
fn lost(surface: &WlSurface) {
    match owner_of(surface) {
        Some(Owner::Switcher) => switcher::lost(),
        Some(Owner::Escape) => escape::let_go(),
        Some(Owner::Arrange) => arrange::lost(),
        None => {}
    }
}

struct Hold {
    session: &'static Session,
    surface: WlSurface,
    layer: ZwlrLayerSurfaceV1,
    buffer: WlBuffer,
}

impl Hold {
    fn new(session: &'static Session) -> io::Result<Self> {
        let queue = &session.queue;
        let buffer = pixel(session)?;
        let surface = session.compositor.create_surface(queue, ());
        // Clicks fall through it.
        let nowhere = session.compositor.create_region(queue, ());
        surface.set_input_region(Some(&nowhere));
        nowhere.destroy();
        let layer = session.layer_shell.get_layer_surface(
            &surface,
            None,
            Layer::Overlay,
            "breve-keys".into(),
            queue,
            (surface.clone(), buffer.clone()),
        );
        layer.set_size(1, 1);
        layer.set_anchor(Anchor::Top | Anchor::Left);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        surface.commit();
        session.flush();
        Ok(Self {
            session,
            surface,
            layer,
            buffer,
        })
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.layer.destroy();
        self.surface.destroy();
        self.buffer.destroy();
        self.session.flush();
    }
}

/// One transparent pixel, for a surface nobody sees.
pub(super) fn pixel(session: &Session) -> io::Result<WlBuffer> {
    let pixel = File::from(memory()?);
    pixel.set_len(4)?;
    let pool = (session.shm).create_pool(pixel.as_fd(), 4, &session.queue, ());
    let buffer = pool.create_buffer(0, 1, 1, 4, Format::Argb8888, &session.queue, ());
    pool.destroy();
    Ok(buffer)
}

fn memory() -> io::Result<OwnedFd> {
    // SAFETY: a plain call with a constant name.
    let fd = unsafe { libc::memfd_create(c"breve-keys".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the descriptor was just made, and nothing else owns it.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

impl Dispatch<ZwlrLayerSurfaceV1, (WlSurface, WlBuffer)> for State {
    fn event(
        _: &mut Self,
        layer: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        (surface, buffer): &(WlSurface, WlBuffer),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, .. } => {
                layer.ack_configure(serial);
                surface.attach(Some(buffer), 0, 0);
                surface.commit();
            }
            zwlr_layer_surface_v1::Event::Closed => lost(surface),
            _ => {}
        }
    }
}

impl Dispatch<WlKeyboard, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Enter { surface, .. } => state.focus = owner_of(&surface),
            wl_keyboard::Event::Leave { surface, .. } => {
                state.focus = None;
                lost(&surface);
            }
            wl_keyboard::Event::Modifiers { mods_depressed, .. } => match state.focus {
                Some(Owner::Switcher) => switcher::modifiers(mods_depressed),
                Some(Owner::Arrange) => arrange::modifiers(mods_depressed),
                Some(Owner::Escape) | None => {}
            },
            wl_keyboard::Event::Key {
                key, state: way, ..
            } => {
                let down = way != WEnum::Value(wl_keyboard::KeyState::Released);
                match state.focus {
                    Some(Owner::Switcher) => switcher::key(key, down),
                    Some(Owner::Escape) => escape::key(key, down),
                    Some(Owner::Arrange) => arrange::key(key, down),
                    None => {}
                }
            }
            _ => {}
        }
    }
}
