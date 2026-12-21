//! The switcher's keys. Wayland gives keys only to the focused surface, and the panel must never
//! hold them past the switch while it folds away, so an unseen one-pixel layer surface takes the
//! keyboard while the switcher is open: Tab, the arrows, Enter and Escape reach it, and so does
//! the release of the key held with Tab. A compositor's own bindings still run meanwhile, so a
//! repeated Alt+Tab comes as another `breve --do switcher`. The rules are `model::switcher::Keys`.

use std::fs::File;
use std::io;
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};

use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_keyboard::{self, WlKeyboard};
use wayland_client::protocol::wl_shm::Format;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1,
};

use crate::log::{LogErr, log};
use crate::os::toplevels::{self, Session, State};
use model::switcher::{Heard, Key, Keys};

type Channel = (async_channel::Sender<Heard>, async_channel::Receiver<Heard>);

static HEARD: OnceLock<Channel> = OnceLock::new();
static ON: AtomicBool = AtomicBool::new(false);
static KEYS: Mutex<Keys> = Mutex::new(Keys::new());
static HOLD: Mutex<Option<Hold>> = Mutex::new(None);

/// The modifiers' bits in a keymap's mask, the same in every keymap.
const SHIFT: u32 = 1;
const HELD: u32 = 1 << 2 | 1 << 3 | 1 << 6;

fn channel() -> &'static Channel {
    HEARD.get_or_init(async_channel::unbounded)
}

fn keys() -> MutexGuard<'static, Keys> {
    KEYS.lock().unwrap_or_else(|err| err.into_inner())
}

fn hold() -> MutexGuard<'static, Option<Hold>> {
    HOLD.lock().unwrap_or_else(|err| err.into_inner())
}

/// What each key taken meant.
pub fn heard() -> async_channel::Receiver<Heard> {
    channel().1.clone()
}

/// Answer `breve --do switcher`, or stop.
pub fn listen(on: bool) {
    ON.store(on, Ordering::Relaxed);
    if !on {
        closed();
    }
}

/// Open the switcher, or step it if it is open.
pub fn asked(back: bool) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    let Some(session) = toplevels::session() else {
        return log("no window switcher: the compositor doesn't list windows");
    };
    let heard = keys().asked(back);
    if let Heard::Open { .. } = heard {
        *hold() = Hold::new(session).log_err();
    }
    channel().0.try_send(heard).log_err();
}

/// The switcher closed: let go of the keyboard.
pub fn closed() {
    keys().closed();
    hold().take();
}

fn pressed(key: Key, down: bool) {
    let verdict = keys().key(key, down);
    if let Some(heard) = verdict.heard {
        channel().0.try_send(heard).log_err();
    }
}

/// The surface that has the keyboard.
struct Hold {
    session: &'static Session,
    surface: WlSurface,
    layer: ZwlrLayerSurfaceV1,
    buffer: WlBuffer,
}

impl Hold {
    fn new(session: &'static Session) -> io::Result<Self> {
        let queue = &session.queue;
        let pixel = File::from(memory()?);
        pixel.set_len(4)?;
        let pool = session.shm.create_pool(pixel.as_fd(), 4, queue, ());
        let buffer = pool.create_buffer(0, 1, 1, 4, Format::Argb8888, queue, ());
        pool.destroy();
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

/// The compositor took the keyboard back (the lock screen, a display gone): with no way to hear
/// the keys, the switcher closes.
fn lost(surface: &WlSurface) {
    if hold().as_ref().is_some_and(|hold| hold.surface == *surface) {
        pressed(Key::Escape, true);
    }
}

impl Dispatch<WlKeyboard, ()> for State {
    fn event(
        _: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Leave { surface, .. } => lost(&surface),
            // Sent once as the surface gets the keyboard too: with nothing held any more, a quick
            // Alt+Tab has already been let go, and switches.
            wl_keyboard::Event::Modifiers { mods_depressed, .. } => {
                pressed(Key::Shift, mods_depressed & SHIFT != 0);
                pressed(Key::Alt, mods_depressed & HELD != 0);
            }
            wl_keyboard::Event::Key { key, state, .. } => {
                let down = state != WEnum::Value(wl_keyboard::KeyState::Released);
                pressed(key_of(key), down);
            }
            _ => {}
        }
    }
}

/// The key with this evdev code (`linux/input-event-codes.h`).
fn key_of(code: u32) -> Key {
    match code {
        1 => Key::Escape,
        15 => Key::Tab,
        28 | 96 => Key::Enter,
        103 => Key::Up,
        105 => Key::Left,
        106 => Key::Right,
        108 => Key::Down,
        _ => Key::Other,
    }
}
