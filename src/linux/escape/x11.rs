//! Escape alone, grabbed from the X server while it is wanted. Each press waits for breve's word: a
//! press something else is in the middle of using goes on to it, as on Windows. Under XWayland only
//! X11 apps' keys come through the server.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{Allow, ConnectionExt, GrabMode, KeyButMask};
use x11rb::rust_connection::RustConnection;

use crate::log::LogErr;

const XK_ESCAPE: u32 = 0xff1b;
/// Bare, and with Caps Lock and Num Lock on, which the server counts as modifiers.
const LOCKS: [u16; 4] = [0, 1 << 1, 1 << 4, 1 << 1 | 1 << 4];

static GRABBER: OnceLock<Option<Grabber>> = OnceLock::new();
/// The last window of breve's own that was given the keyboard: Escape is its own while it has it.
static OWN: AtomicU32 = AtomicU32::new(0);

pub(in crate::os) fn note_own(window: u32) {
    OWN.store(window, Ordering::Relaxed);
}

type Failed = Box<dyn std::error::Error + Send + Sync>;

struct Grabber {
    connection: RustConnection,
    root: u32,
    escape: u8,
}

pub(super) fn take(on: bool) {
    // Nothing to give back before the first grab.
    if !on && GRABBER.get().is_none() {
        return;
    }
    if let Some(grabber) = GRABBER.get_or_init(|| Grabber::new().log_err()) {
        grabber.take(on).log_err();
        static LISTENING: OnceLock<()> = OnceLock::new();
        LISTENING.get_or_init(|| {
            (std::thread::Builder::new().name("breve-escape".into()))
                .spawn(|| grabber.listen().log_err())
                .log_err();
        });
    }
}

impl Grabber {
    fn new() -> Result<Self, Failed> {
        let (connection, screen) = RustConnection::connect(None)?;
        let setup = connection.setup();
        let root = setup.roots[screen].root;
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let map = (connection.get_keyboard_mapping(first, last - first + 1)?).reply()?;
        let each = usize::from(map.keysyms_per_keycode).max(1);
        let escape = (first..=last)
            .zip(map.keysyms.chunks(each))
            .find_map(|(code, syms)| syms.contains(&XK_ESCAPE).then_some(code))
            .ok_or("no Escape key")?;
        Ok(Self {
            connection,
            root,
            escape,
        })
    }

    fn take(&self, on: bool) -> Result<(), Failed> {
        for locks in LOCKS {
            if on {
                self.connection.grab_key(
                    false,
                    self.root,
                    locks.into(),
                    self.escape,
                    GrabMode::ASYNC,
                    GrabMode::SYNC,
                )?;
            } else {
                self.connection
                    .ungrab_key(self.escape, self.root, locks.into())?;
            }
        }
        Ok(self.connection.flush()?)
    }

    fn listen(&self) -> Result<(), Failed> {
        loop {
            let Event::KeyPress(press) = self.connection.wait_for_event()? else {
                continue;
            };
            let busy = self.busy(press.state)?;
            let answer = if busy {
                Allow::REPLAY_KEYBOARD
            } else {
                Allow::ASYNC_KEYBOARD
            };
            self.connection.allow_events(answer, press.time)?;
            self.connection.flush()?;
            if !busy {
                super::pressed();
            }
        }
    }

    /// Escape belongs to a drag, or to a window of breve's own. A menu holds the keyboard, so the
    /// grab never sees its keys.
    fn busy(&self, held: KeyButMask) -> Result<bool, Failed> {
        let buttons = KeyButMask::BUTTON1 | KeyButMask::BUTTON2 | KeyButMask::BUTTON3;
        let own = OWN.load(Ordering::Relaxed);
        let focused = self.connection.get_input_focus()?.reply()?.focus;
        Ok(held.intersects(buttons) || (own != 0 && focused == own))
    }
}
