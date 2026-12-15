//! Keeping keys from the app in front, for Wipedown: a low-level keyboard hook on a thread of its
//! own, installed only while a wipe lasts. It swallows every key press, tells the UI thread about
//! Escape, and lets everything through once the wipe's time is up, whatever else happens, so a
//! stuck UI can never leave the keyboard dead.

use std::sync::Mutex;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, MSG,
    PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN,
    WM_QUIT, WM_SYSKEYDOWN,
};

use crate::log::LogErr;

/// How long past its end the hook keeps swallowing, in case the end is a moment late.
const GRACE: Duration = Duration::from_secs(2);

struct Lock {
    thread: u32,
    until: Instant,
    escapes: async_channel::Sender<()>,
    /// Keys whose press was swallowed: their release is too, so no app sees half a key.
    held: [bool; 256],
}

static LOCK: Mutex<Option<Lock>> = Mutex::new(None);

/// Swallow the keyboard until `until`. Each Escape pressed is sent on `escapes`.
pub fn lock(until: Instant, escapes: async_channel::Sender<()>) {
    unlock();
    let (ready, installed) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("breve-wipedown".into())
        .spawn(move || unsafe {
            let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_proc), None, 0) {
                Ok(hook) => hook,
                Err(err) => {
                    eprintln!("breve: could not lock the keyboard: {err}");
                    ready.send(None).log_err();
                    return;
                }
            };
            ready.send(Some(GetCurrentThreadId())).log_err();
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                DispatchMessageW(&msg);
            }
            UnhookWindowsHookEx(hook).log_err();
        });
    if spawned.is_err() {
        return;
    }
    if let Ok(Some(thread)) = installed.recv() {
        *LOCK.lock().unwrap_or_else(|err| err.into_inner()) = Some(Lock {
            thread,
            until,
            escapes,
            held: [false; 256],
        });
    }
}

/// Let the keyboard through again and end the hook's thread.
pub fn unlock() {
    let lock = LOCK.lock().unwrap_or_else(|err| err.into_inner()).take();
    if let Some(lock) = lock {
        // SAFETY: posting to a thread of ours; it unhooks once its loop ends on WM_QUIT.
        unsafe { PostThreadMessageW(lock.thread, WM_QUIT, WPARAM(0), LPARAM(0)) }.log_err();
    }
}

unsafe extern "system" fn key_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, `lparam` points at the key's KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let message = wparam.0 as u32;
        let down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
        // The hook has no time to wait for the UI thread: a lock being changed lets the key by.
        if let Ok(mut lock) = LOCK.try_lock()
            && let Some(lock) = lock.as_mut()
            && Instant::now() < lock.until + GRACE
        {
            let key = (info.vkCode as usize).min(255);
            if down {
                lock.held[key] = true;
                if info.vkCode == u32::from(VK_ESCAPE.0) {
                    lock.escapes.try_send(()).ok();
                }
                return LRESULT(1);
            }
            if std::mem::take(&mut lock.held[key]) {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}
