//! The held key is grabbed from the X server, which then sends breve every key until it is let go.
//! The grab freezes the keyboard at each one, so a key that means nothing here is handed on to the
//! app in front as if there had been no grab, and with it the rest of the hold. The rules are
//! `model::arrange::Keys`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::xkb::{self, BoolCtrl, ConnectionExt as _, Group, ID, PerClientFlag};
use x11rb::protocol::xproto::{Allow, ConnectionExt as _, GrabMode, ModMask};
use x11rb::rust_connection::RustConnection;

use crate::log::{LogErr, log};
use crate::os::x11;
use model::arrange::{Heard, Key, Keys, Side, Trigger};

const XK_CAPS_LOCK: u32 = 0xffe5;
const XK_CONTROL_R: u32 = 0xffe4;

type Failed = Box<dyn std::error::Error + Send + Sync>;
type Channel = (async_channel::Sender<Heard>, async_channel::Receiver<Heard>);

static HEARD: OnceLock<Channel> = OnceLock::new();
static GRABBER: OnceLock<Option<Grabber>> = OnceLock::new();

fn channel() -> &'static Channel {
    HEARD.get_or_init(async_channel::unbounded)
}

/// What each key meant.
pub fn heard() -> async_channel::Receiver<Heard> {
    channel().1.clone()
}

/// Listen for `trigger` held, or stop.
pub fn listen(trigger: Option<Trigger>) {
    if !x11::on() {
        if trigger.is_some() {
            log("arranging windows needs an X11 desktop");
        }
        return;
    }
    // Nothing to give back before the first grab.
    if trigger.is_none() && GRABBER.get().is_none() {
        return;
    }
    if let Some(grabber) = GRABBER.get_or_init(|| Grabber::new().log_err()) {
        grabber.take(trigger).log_err();
        static LISTENING: AtomicBool = AtomicBool::new(false);
        if !LISTENING.swap(true, Ordering::Relaxed) {
            (std::thread::Builder::new().name("breve-arrange-keys".into()))
                .spawn(|| grabber.run().log_err())
                .log_err();
        }
    }
}

struct Grabber {
    connection: RustConnection,
    root: u32,
    first: u8,
    /// Each keycode's keysyms, `each` apiece from keycode `first` on.
    syms: Vec<u32>,
    each: usize,
    keys: Mutex<Option<(Trigger, Keys)>>,
}

impl Grabber {
    fn new() -> Result<Self, Failed> {
        let (connection, screen) = RustConnection::connect(None)?;
        let setup = connection.setup();
        let root = setup.roots[screen].root;
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let map = (connection.get_keyboard_mapping(first, last - first + 1)?).reply()?;
        // A held key otherwise repeats as let go and pressed again, which would step the sizes.
        if connection
            .extension_information(xkb::X11_EXTENSION_NAME)?
            .is_some()
        {
            connection.xkb_use_extension(1, 0)?.reply()?;
            let repeat = PerClientFlag::DETECTABLE_AUTO_REPEAT;
            let none = BoolCtrl::default();
            connection
                .xkb_per_client_flags(ID::USE_CORE_KBD.into(), repeat, repeat, none, none, none)?
                .reply()?;
        }
        Ok(Self {
            connection,
            root,
            first,
            each: usize::from(map.keysyms_per_keycode).max(1),
            syms: map.keysyms,
            keys: Mutex::new(None),
        })
    }

    /// The keycodes with `sym` on them.
    fn codes(&self, sym: u32) -> Vec<u8> {
        (self.first..=u8::MAX)
            .zip(self.syms.chunks(self.each))
            .filter_map(|(code, syms)| syms.contains(&sym).then_some(code))
            .collect()
    }

    fn take(&self, trigger: Option<Trigger>) -> Result<(), Failed> {
        let mut keys = self.keys.lock().unwrap_or_else(|err| err.into_inner());
        if let Some((held, _)) = keys.take() {
            for code in self.codes(sym_of(held)) {
                self.connection.ungrab_key(code, self.root, ModMask::ANY)?;
            }
        }
        if let Some(trigger) = trigger {
            for code in self.codes(sym_of(trigger)) {
                self.connection
                    .grab_key(
                        false,
                        self.root,
                        ModMask::ANY,
                        code,
                        GrabMode::ASYNC,
                        GrabMode::SYNC,
                    )?
                    .check()?;
            }
            *keys = Some((trigger, Keys::new(trigger)));
        }
        Ok(self.connection.flush()?)
    }

    fn run(&self) -> Result<(), Failed> {
        loop {
            let (key, down) = match self.connection.wait_for_event()? {
                Event::KeyPress(key) => (key, true),
                Event::KeyRelease(key) => (key, false),
                _ => continue,
            };
            let handed_on = self.heard(key.detail, down);
            let answer = if handed_on {
                Allow::REPLAY_KEYBOARD
            } else {
                Allow::SYNC_KEYBOARD
            };
            self.connection.allow_events(answer, key.time)?;
            self.connection.flush()?;
        }
    }

    /// Tell what the key meant; whether it, and the rest of the hold, are the app's.
    fn heard(&self, code: u8, down: bool) -> bool {
        let mut keys = self.keys.lock().unwrap_or_else(|err| err.into_inner());
        let Some((trigger, keys)) = keys.as_mut() else {
            return true;
        };
        let key = self.key_of(code, *trigger);
        let free = || super::front().is_some();
        let now = Instant::now();
        let verdict = keys.key(key, down, now, free);
        if let Some(heard) = verdict.heard {
            channel().0.try_send(heard).log_err();
        }
        match key {
            // Nothing to arrange.
            Key::Trigger if down && verdict.heard.is_none() => true,
            Key::Trigger => {
                // The server toggled Caps Lock as it was pressed, tap or not.
                if !down && !verdict.tap && *trigger == Trigger::CapsLock {
                    self.toggle_back().log_err();
                }
                false
            }
            Key::Other if down => {
                // The grab ends here, so the release never comes.
                keys.key(Key::Trigger, false, now, || false);
                true
            }
            Key::Other
            | Key::Shift
            | Key::Arrow(_)
            | Key::Space
            | Key::Enter
            | Key::Backspace
            | Key::Tab
            | Key::Escape => false,
        }
    }

    /// Put Caps Lock back as it was before it was held.
    fn toggle_back(&self) -> Result<(), Failed> {
        let keyboard = ID::USE_CORE_KBD.into();
        let locked = (self.connection.xkb_get_state(keyboard)?.reply()?).locked_mods;
        let before = if u16::from(locked) & u16::from(ModMask::LOCK) == 0 {
            ModMask::LOCK
        } else {
            ModMask::default()
        };
        let none = ModMask::default();
        self.connection.xkb_latch_lock_state(
            keyboard,
            ModMask::LOCK,
            before,
            false,
            Group::M1,
            none,
            false,
            0,
        )?;
        Ok(self.connection.flush()?)
    }

    fn key_of(&self, code: u8, trigger: Trigger) -> Key {
        let at = usize::from(code.saturating_sub(self.first)) * self.each;
        let syms = self.syms.get(at..at + self.each).unwrap_or_default();
        if syms.contains(&sym_of(trigger)) {
            return Key::Trigger;
        }
        match syms.first() {
            Some(0xffe1 | 0xffe2) => Key::Shift,
            Some(0xff51) => Key::Arrow(Side::Left),
            Some(0xff52) => Key::Arrow(Side::Up),
            Some(0xff53) => Key::Arrow(Side::Right),
            Some(0xff54) => Key::Arrow(Side::Down),
            Some(0x0020) => Key::Space,
            Some(0xff0d) => Key::Enter,
            Some(0xff08) => Key::Backspace,
            Some(0xff09) => Key::Tab,
            Some(0xff1b) => Key::Escape,
            Some(_) | None => Key::Other,
        }
    }
}

fn sym_of(trigger: Trigger) -> u32 {
    match trigger {
        Trigger::CapsLock => XK_CAPS_LOCK,
        Trigger::RightCtrl => XK_CONTROL_R,
    }
}
