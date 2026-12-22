//! Watching for a snippet's keyword in what is typed into any app. Raw Input tells a message-only
//! window of each key after the fact, so typing never waits on breve as it would on a low-level
//! hook. It is asked for only while there is a keyword to find. The keys are read in the layout of
//! the window in front and only the last few are kept, in memory (`model::snippets::expand`).

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, mpsc};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetKeyboardLayout, ToUnicodeEx, VIRTUAL_KEY, VK_BACK,
    VK_CAPITAL, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NUMLOCK,
    VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SCROLL, VK_SHIFT,
};
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RAWKEYBOARD, RID_INPUT,
    RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEKEYBOARD, RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetForegroundWindow,
    GetMessageW, GetWindowThreadProcessId, HWND_MESSAGE, MSG, PostThreadMessageW, RI_KEY_BREAK,
    RI_KEY_E0, RegisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_INPUT, WM_QUIT, WNDCLASSW,
};
use windows::core::{PCWSTR, w};

use super::insert;
use crate::log::LogErr;
use model::snippets::expand::{Key, Match, Typed, Watched};

/// Every app takes typed text here.
pub fn works() -> bool {
    true
}

/// Whether text can be put into the app in front.
pub fn reaches() -> bool {
    true
}

struct Watch {
    watched: Watched,
    matched: Option<fn(Match)>,
    /// The watching thread's id, while there is one.
    thread: Option<u32>,
}

static WATCH: Mutex<Option<Watch>> = Mutex::new(None);
/// The left button was pressed since the last key, so the caret may have moved.
static CLICKED: AtomicBool = AtomicBool::new(false);

fn watch_state() -> MutexGuard<'static, Option<Watch>> {
    WATCH.lock().unwrap_or_else(|err| err.into_inner())
}

/// The mouse hook saw the left button go down.
pub(super) fn clicked() {
    CLICKED.store(true, Ordering::Relaxed);
}

/// Look for `watched`'s keywords from now on, in place of those before, and run `matched` with
/// each one typed, on a thread of its own. With none to look for, nothing listens.
pub fn watch(watched: Watched, matched: fn(Match)) {
    let mut state = watch_state();
    let thread = state.as_ref().and_then(|watch| watch.thread);
    let wanted = !watched.is_empty();
    let thread = match (wanted, thread) {
        (true, None) => spawn(),
        (false, Some(thread)) => {
            // SAFETY: posting to a thread of ours, which ends its loop on WM_QUIT.
            unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) }.log_err();
            None
        }
        (true, Some(_)) | (false, None) => thread,
    };
    *state = Some(Watch {
        watched,
        matched: Some(matched),
        thread,
    });
}

/// Take `typed` out from before the caret of the app in front, type `text` there, and step the
/// caret back by `back` characters; whether it went. Waits on that app: not on the UI thread.
pub fn replace(typed: &str, text: &str, back: usize) -> bool {
    insert::insert(typed.chars().count(), text, back)
}

/// The watching thread, once it hears keys, or `None` if Windows refused.
fn spawn() -> Option<u32> {
    let (ready, started) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("breve-typing".into())
        .spawn(move || match unsafe { listen() } {
            Ok(window) => {
                ready.send(Some(unsafe { GetCurrentThreadId() })).log_err();
                unsafe { run(window) };
            }
            Err(err) => {
                eprintln!("breve: snippets don't expand: {err}");
                ready.send(None).log_err();
            }
        });
    spawned.log_err()?;
    started.recv().ok().flatten()
}

fn keyboards(flags: windows::Win32::UI::Input::RAWINPUTDEVICE_FLAGS, to: HWND) -> RAWINPUTDEVICE {
    // The generic desktop page's keyboards.
    RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 6,
        dwFlags: flags,
        hwndTarget: to,
    }
}

unsafe fn listen() -> windows::core::Result<HWND> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        let class = w!("breve.typing");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: module.into(),
            lpszClassName: class,
            ..Default::default()
        });
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            PCWSTR::null(),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(module.into()),
            None,
        )?;
        let device = [keyboards(RIDEV_INPUTSINK, window)];
        RegisterRawInputDevices(&device, size_of::<RAWINPUTDEVICE>() as u32)?;
        Ok(window)
    }
}

unsafe fn run(window: HWND) {
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
        let device = [keyboards(RIDEV_REMOVE, HWND::default())];
        RegisterRawInputDevices(&device, size_of::<RAWINPUTDEVICE>() as u32).log_err();
        DestroyWindow(window).log_err();
    }
}

thread_local! {
    static LISTENER: RefCell<Listener> = RefCell::new(Listener::default());
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_INPUT
        && let Some(raw) = unsafe { read(lparam) }
    {
        let key = LISTENER.with(|listener| listener.borrow_mut().heard(&raw));
        if let Some(key) = key {
            pressed(key);
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

unsafe fn read(lparam: LPARAM) -> Option<RAWKEYBOARD> {
    let mut raw = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    // SAFETY: `raw` is as big as `size` says, and a keyboard's input always fits it.
    unsafe {
        let got = GetRawInputData(
            HRAWINPUT(lparam.0 as *mut _),
            RID_INPUT,
            Some((&raw mut raw).cast()),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        );
        if got == u32::MAX || raw.header.dwType != RIM_TYPEKEYBOARD.0 {
            return None;
        }
        Some(raw.data.keyboard)
    }
}

fn pressed(key: Key) {
    let found = {
        let state = watch_state();
        let Some(watch) = state.as_ref() else {
            return;
        };
        let found = LISTENER.with(|listener| {
            let mut listener = listener.borrow_mut();
            listener.typed.key(key, &watch.watched)
        });
        found.zip(watch.matched)
    };
    let Some((found, matched)) = found else {
        return;
    };
    std::thread::Builder::new()
        .name("breve-snippet".into())
        .spawn(move || matched(found))
        .log_err();
}

/// A modifier's two keys, held or not.
#[derive(Clone, Copy, Default)]
struct Held {
    left: bool,
    right: bool,
}

impl Held {
    fn any(self) -> bool {
        self.left || self.right
    }

    fn set(&mut self, right: bool, down: bool) {
        *(if right {
            &mut self.right
        } else {
            &mut self.left
        }) = down;
    }

    /// As the keys are now: some went unheard, to an elevated window or a locked screen.
    fn now(left: VIRTUAL_KEY, right: VIRTUAL_KEY) -> Held {
        // SAFETY: reads a key's state; no pointers involved.
        let down = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0;
        Held {
            left: down(left),
            right: down(right),
        }
    }
}

#[derive(Default)]
struct Listener {
    typed: Typed,
    /// The window in front at the last key, as an address, and whether it is breve's own.
    front: usize,
    ours: bool,
    shift: Held,
    ctrl: Held,
    alt: Held,
    win: Held,
}

impl Listener {
    /// What a raw key did to the text being typed; None if nothing.
    fn heard(&mut self, raw: &RAWKEYBOARD) -> Option<Key> {
        let down = u32::from(raw.Flags) & RI_KEY_BREAK == 0;
        let extended = u32::from(raw.Flags) & RI_KEY_E0 != 0;
        // SAFETY: reads which window is in front.
        let front = unsafe { GetForegroundWindow() };
        let moved = self.follow(front);
        match VIRTUAL_KEY(raw.VKey) {
            // Both Shifts are one key here; only the scan code tells them apart.
            VK_SHIFT => self.shift.set(raw.MakeCode == 0x36, down),
            VK_CONTROL => self.ctrl.set(extended, down),
            VK_MENU => self.alt.set(extended, down),
            VK_LWIN => self.win.set(false, down),
            VK_RWIN => self.win.set(true, down),
            VK_CAPITAL | VK_NUMLOCK | VK_SCROLL => {}
            // Sent as part of another key's sequence, a key of its own to nobody.
            VIRTUAL_KEY(0xff) => {}
            _ if !down => {}
            key => {
                // Taken even when the window changed: a click left for the next key would drop this one.
                let clicked = CLICKED.swap(false, Ordering::Relaxed);
                if moved || clicked {
                    self.typed.key(Key::Other, &Watched::default());
                }
                return Some(match self.ours {
                    true => Key::Other,
                    false => self.meaning(key, raw.MakeCode, front),
                });
            }
        }
        None
    }

    /// Note the window in front; whether it changed.
    fn follow(&mut self, front: HWND) -> bool {
        if front.0 as usize == self.front {
            return false;
        }
        self.front = front.0 as usize;
        let mut process = 0;
        // SAFETY: `process` outlives the call; a window that is gone leaves it 0.
        self.ours = unsafe {
            GetWindowThreadProcessId(front, Some(&mut process));
            process == GetCurrentProcessId()
        };
        self.shift = Held::now(VK_LSHIFT, VK_RSHIFT);
        self.ctrl = Held::now(VK_LCONTROL, VK_RCONTROL);
        self.alt = Held::now(VK_LMENU, VK_RMENU);
        self.win = Held::now(VK_LWIN, VK_RWIN);
        true
    }

    fn meaning(&self, key: VIRTUAL_KEY, scan: u16, front: HWND) -> Key {
        let (ctrl, alt) = (self.ctrl.any(), self.alt.any());
        // Ctrl and Alt together are AltGr, which types characters in many layouts.
        if ctrl != alt || self.win.any() {
            return Key::Other;
        }
        if key == VK_BACK {
            return if ctrl { Key::Other } else { Key::Backspace };
        }
        let mut state = [0u8; 256];
        let mut hold = |key: VIRTUAL_KEY, on: bool| {
            state[usize::from(key.0)] = if on { 0x80 } else { 0 };
        };
        hold(VK_SHIFT, self.shift.any());
        hold(VK_CONTROL, ctrl);
        hold(VK_MENU, alt);
        // SAFETY: `state` and `typed` outlive the calls. The flag leaves the keyboard's own dead
        // key alone, which the app in front is about to use.
        let (count, typed) = unsafe {
            state[usize::from(VK_CAPITAL.0)] = (GetKeyState(i32::from(VK_CAPITAL.0)) & 1) as u8;
            let layout = GetKeyboardLayout(GetWindowThreadProcessId(front, None));
            let mut typed = [0u16; 8];
            const KEEP_STATE: u32 = 1 << 2;
            let count = ToUnicodeEx(
                u32::from(key.0),
                u32::from(scan),
                &state,
                &mut typed,
                KEEP_STATE,
                Some(layout),
            );
            (count, typed)
        };
        // A dead key (-1) types with the next one, in a way only the app in front knows.
        let units = usize::try_from(count).unwrap_or(0).min(typed.len());
        let mut chars = char::decode_utf16(typed[..units].iter().copied());
        match (chars.next(), chars.next()) {
            (Some(Ok(typed)), None) if !typed.is_control() => Key::Char(typed),
            _ => Key::Other,
        }
    }
}
