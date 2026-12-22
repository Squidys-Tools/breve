//! Snippets typed out in other apps, with breve as the desktop's input method
//! (`input-method-v2`: Sway, Hyprland, niri, river, labwc; not GNOME or KDE). An app that takes
//! one tells of the text before its caret as it changes, so breve finds a keyword there without
//! ever reading the keyboard, then asks for it to be taken out and the snippet put in. There is
//! room for one input method on a desktop, so breve leaves it to fcitx or IBus where the session
//! names one. It binds only while there is a keyword to find.

use std::fs::File;
use std::io::Write;
use std::os::fd::{AsFd, FromRawFd};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_callback::WlCallback, wl_registry::WlRegistry, wl_seat::WlSeat};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::ContentPurpose;
use wayland_protocols_misc::zwp_input_method_v2::client::{
    zwp_input_method_manager_v2::ZwpInputMethodManagerV2,
    zwp_input_method_v2::{self, ZwpInputMethodV2},
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};

use crate::log::{LogErr, log};
use model::snippets::expand::{Match, Watched, caught_up, grown};

/// The longest text one `commit_string` takes, under the protocol's 4000 bytes.
const CHUNK: usize = 3000;
/// How long the app in front gets to take the caret back.
const APP_BACK: Duration = Duration::from_millis(800);
/// evdev's Left, and the same key in a keymap, which counts from 8.
const LEFT: u32 = 105;
const KEYMAP: &str = "xkb_keymap {
xkb_keycodes \"breve\" { minimum = 8; maximum = 255; <LEFT> = 113; };
xkb_types \"breve\" { include \"complete\" };
xkb_compatibility \"breve\" { include \"complete\" };
xkb_symbols \"breve\" { key <LEFT> { [ Left ] }; };
};
";

struct Watch {
    watched: Watched,
    matched: fn(Match),
    session: Option<Arc<Session>>,
}

static WATCH: Mutex<Option<Watch>> = Mutex::new(None);
/// Whether the last try to become the input method came to anything.
static WORKS: AtomicBool = AtomicBool::new(true);

fn watch_state() -> MutexGuard<'static, Option<Watch>> {
    WATCH.lock().unwrap_or_else(|err| err.into_inner())
}

/// Whether keywords expand on this desktop, as far as breve has found out.
pub fn works() -> bool {
    WORKS.load(Ordering::Relaxed)
}

/// Look for `watched`'s keywords from now on, in place of those before, and run `matched` with
/// each one typed, on a thread of its own. With none to look for, breve is no input method.
pub fn watch(watched: Watched, matched: fn(Match)) {
    let mut state = watch_state();
    let session = state.take().and_then(|watch| watch.session);
    let session = match (watched.is_empty(), session) {
        (false, None) => connect(),
        (true, Some(session)) => {
            session.end();
            None
        }
        (_, session) => session,
    };
    *state = Some(Watch {
        watched,
        matched,
        session,
    });
}

/// Take `typed` out from before the caret of the app in front, put `text` there, and step the
/// caret back by `back` characters; whether it was asked.
pub fn replace(typed: &str, text: &str, back: usize) -> bool {
    let session = watch_state()
        .as_ref()
        .and_then(|watch| watch.session.clone());
    session.is_some_and(|session| session.replace(typed, text, back))
}

/// Whether text can be put into an app here: breve is the desktop's input method now.
pub fn reaches() -> bool {
    works() && (watch_state().as_ref()).is_some_and(|watch| watch.session.is_some())
}

/// Wait, briefly, for an app that takes an input method to get the caret from a window of breve's
/// that is closing.
pub(super) fn app_is_back() -> bool {
    let session = watch_state()
        .as_ref()
        .and_then(|watch| watch.session.clone());
    session.is_some_and(|session| session.next_app())
}

/// The input method the session's environment names, if any.
fn other(var: impl Fn(&str) -> Option<String>) -> Option<String> {
    let modifiers = var("XMODIFIERS").and_then(|value| {
        let (_, name) = value.split_once("@im=")?;
        Some(name.to_owned())
    });
    let modules = ["GTK_IM_MODULE", "QT_IM_MODULE", "INPUT_METHOD"].map(var);
    (modules.into_iter().chain([modifiers]).flatten())
        .map(|name| name.to_lowercase())
        .find(|name| {
            let known = [
                "fcitx", "ibus", "kime", "uim", "scim", "nimf", "hime", "gcin",
            ];
            known.iter().any(|known| name.starts_with(known))
        })
}

fn connect() -> Option<Arc<Session>> {
    if let Some(name) = other(|name| std::env::var(name).ok()) {
        log(&format!(
            "snippets don't expand: {name} is the input method"
        ));
        WORKS.store(false, Ordering::Relaxed);
        return None;
    }
    let bound = bind();
    WORKS.store(bound.is_some(), Ordering::Relaxed);
    let Some((session, queue)) = bound else {
        log("snippets don't expand: the compositor takes no input method");
        return None;
    };
    let session = Arc::new(session);
    let state = State {
        session: session.clone(),
        pending: Pending::default(),
    };
    std::thread::Builder::new()
        .name("breve-typing".into())
        .spawn(move || run(state, queue))
        .log_err()?;
    Some(session)
}

struct Session {
    connection: Connection,
    queue: QueueHandle<State>,
    method: ZwpInputMethodV2,
    /// Presses Left, for a snippet's `{cursor}`; not every compositor lets one be made.
    keyboard: Option<ZwpVirtualKeyboardV1>,
    /// How many times the compositor said `done`, which each `commit` names.
    serial: AtomicU32,
    /// An app that takes an input method has the caret.
    active: AtomicBool,
    /// The text before its caret, once it has told, and not a password.
    before: Mutex<Option<String>>,
    /// How many times an app got the caret.
    apps: Mutex<u32>,
    app: Condvar,
    ended: AtomicBool,
}

fn bind() -> Option<(Session, EventQueue<State>)> {
    let connection = Connection::connect_to_env().ok()?;
    let (globals, queue) = registry_queue_init::<State>(&connection).log_err()?;
    let handle = queue.handle();
    let manager: ZwpInputMethodManagerV2 = globals.bind(&handle, 1..=1, ()).ok()?;
    let seat: WlSeat = globals.bind(&handle, 1..=1, ()).ok()?;
    let keyboards = globals.bind::<ZwpVirtualKeyboardManagerV1, _, _>(&handle, 1..=1, ());
    let keyboard = keyboards.ok().and_then(|manager| {
        let keymap = keymap().log_err()?;
        let keyboard = manager.create_virtual_keyboard(&seat, &handle, ());
        // 1: the XKB text format.
        keyboard.keymap(1, keymap.as_fd(), KEYMAP.len() as u32 + 1);
        Some(keyboard)
    });
    let session = Session {
        method: manager.get_input_method(&seat, &handle, ()),
        keyboard,
        serial: AtomicU32::new(0),
        active: AtomicBool::new(false),
        before: Mutex::new(None),
        apps: Mutex::new(0),
        app: Condvar::new(),
        ended: AtomicBool::new(false),
        connection,
        queue: handle,
    };
    session.connection.flush().log_err()?;
    Some((session, queue))
}

/// The keymap in a file of no name, ending in the zero its reader maps up to.
fn keymap() -> std::io::Result<File> {
    // SAFETY: the name is a NUL-terminated literal, and the descriptor is new and ours to own.
    let mut file = unsafe {
        let fd = libc::memfd_create(c"breve-keymap".as_ptr(), libc::MFD_CLOEXEC);
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        File::from_raw_fd(fd)
    };
    file.write_all(KEYMAP.as_bytes())?;
    file.write_all(&[0])?;
    Ok(file)
}

impl Session {
    fn replace(&self, typed: &str, text: &str, back: usize) -> bool {
        if !self.active.load(Ordering::Relaxed) {
            return false;
        }
        let caught_up = match typed {
            // Not every app that takes text tells of its own.
            "" => Some((0, text.to_owned())),
            _ => (self.before().as_deref()).and_then(|before| caught_up(before, typed, text, back)),
        };
        let Some((delete, text)) = caught_up else {
            return false;
        };
        let serial = self.serial.load(Ordering::Relaxed);
        if delete > 0 {
            self.method.delete_surrounding_text(delete as u32, 0);
        }
        let mut rest = text.as_str();
        loop {
            let (now, later) = rest.split_at(rest.floor_char_boundary(CHUNK));
            if !now.is_empty() {
                self.method.commit_string(now.to_owned());
            }
            self.method.commit(serial);
            rest = later;
            if rest.is_empty() {
                break;
            }
        }
        match &self.keyboard {
            Some(keyboard) => {
                for at in 0..2 * back as u32 {
                    keyboard.key(at, LEFT, 1 - at % 2);
                }
            }
            None if back > 0 => log("the caret stays at the snippet's end: no virtual keyboard"),
            None => {}
        }
        self.connection.flush().log_err().is_some()
    }

    fn next_app(&self) -> bool {
        let apps = self.apps.lock().unwrap_or_else(|err| err.into_inner());
        let so_far = *apps;
        let waited = (self.app).wait_timeout_while(apps, APP_BACK, |apps| *apps == so_far);
        waited.is_ok_and(|(_, waited)| !waited.timed_out()) && self.active.load(Ordering::Relaxed)
    }

    fn before(&self) -> MutexGuard<'_, Option<String>> {
        self.before.lock().unwrap_or_else(|err| err.into_inner())
    }

    fn end(&self) {
        self.ended.store(true, Ordering::Relaxed);
        self.active.store(false, Ordering::Relaxed);
        self.method.destroy();
        if let Some(keyboard) = &self.keyboard {
            keyboard.destroy();
        }
        // Its answer wakes the thread, which then sees that it ended.
        self.connection.display().sync(&self.queue, ());
        self.connection.flush().log_err();
    }
}

/// What the compositor said since the last `done`.
#[derive(Default)]
struct Pending {
    activated: bool,
    deactivated: bool,
    before: Option<String>,
    secret: Option<bool>,
}

struct State {
    session: Arc<Session>,
    pending: Pending,
}

fn run(mut state: State, mut queue: EventQueue<State>) {
    let session = state.session.clone();
    while !session.ended.load(Ordering::Relaxed) {
        if queue.blocking_dispatch(&mut state).log_err().is_none() {
            return;
        }
    }
}

impl State {
    fn done(&mut self) {
        self.session.serial.fetch_add(1, Ordering::Relaxed);
        let pending = std::mem::take(&mut self.pending);
        if pending.deactivated || pending.activated {
            *self.session.before() = None;
            self.session
                .active
                .store(pending.activated, Ordering::Relaxed);
        }
        if pending.secret == Some(true) {
            // Nothing is read from it, and it can't be written to by mistake.
            self.session.active.store(false, Ordering::Relaxed);
        }
        if pending.activated {
            *(self.session.apps.lock()).unwrap_or_else(|err| err.into_inner()) += 1;
            self.session.app.notify_all();
        }
        if !self.session.active.load(Ordering::Relaxed) {
            return;
        }
        let Some(now) = pending.before else {
            return;
        };
        // Not by the cause an app gives: GTK says "input method" for ordinary keys too.
        let before = self.session.before().replace(now.clone());
        if before.is_some_and(|before| grown(&before, &now)) {
            found(&now);
        }
    }
}

fn found(before: &str) {
    let found = {
        let state = watch_state();
        (state.as_ref()).and_then(|watch| Some((watch.watched.ending(before)?, watch.matched)))
    };
    if let Some((found, matched)) = found {
        std::thread::Builder::new()
            .name("breve-snippet".into())
            .spawn(move || matched(found))
            .log_err();
    }
}

impl Dispatch<ZwpInputMethodV2, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwpInputMethodV2,
        event: zwp_input_method_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwp_input_method_v2::Event;
        let pending = &mut state.pending;
        match event {
            Event::Activate => {
                *pending = Pending {
                    activated: true,
                    ..Pending::default()
                }
            }
            Event::Deactivate => pending.deactivated = true,
            Event::SurroundingText { text, cursor, .. } => {
                pending.before = text.get(..cursor as usize).map(str::to_owned);
            }
            Event::ContentType { purpose, .. } => {
                pending.secret = Some(matches!(
                    purpose,
                    WEnum::Value(ContentPurpose::Password | ContentPurpose::Pin)
                ));
            }
            Event::Done => state.done(),
            Event::Unavailable => {
                log("snippets don't expand: another input method is running");
                WORKS.store(false, Ordering::Relaxed);
                state.session.active.store(false, Ordering::Relaxed);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlCallback, ()> for State {
    fn event(
        _: &mut Self,
        _: &WlCallback,
        _: <WlCallback as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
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

delegate_noop!(State: ignore WlSeat);
delegate_noop!(State: ZwpInputMethodManagerV2);
delegate_noop!(State: ZwpVirtualKeyboardManagerV1);
delegate_noop!(State: ZwpVirtualKeyboardV1);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_input_method_is_seen_in_the_environment() {
        let named = |name: &'static str, value: &'static str| {
            other(move |asked| (asked == name).then(|| value.to_owned()))
        };
        assert_eq!(named("XMODIFIERS", "@im=fcitx").as_deref(), Some("fcitx"));
        assert_eq!(named("GTK_IM_MODULE", "ibus").as_deref(), Some("ibus"));
        assert_eq!(named("GTK_IM_MODULE", "wayland"), None);
        assert_eq!(named("XMODIFIERS", "@im=none"), None);
        assert_eq!(other(|_| None), None);
    }
}
