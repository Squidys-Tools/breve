//! The HUDs' low-level keyboard hook, on a thread of its own, installed only while a HUD needs it: the
//! volume keys it swallows for `volume`, and Caps Lock and Num Lock it watches (never swallows)
//! for the lock HUD. Every other key passes straight through.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VIRTUAL_KEY, VK_CAPITAL, VK_NUMLOCK,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, MSG,
    PostThreadMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL,
    WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
};

use crate::log::LogErr;
use crate::os::{arrange, volume};
use model::hud::{Lock, LockKey, LockWatch};

static VOLUME: AtomicBool = AtomicBool::new(false);
static LOCKS: AtomicBool = AtomicBool::new(false);
static REPORT_LOCK: OnceLock<Box<dyn Fn(Lock) + Send + Sync>> = OnceLock::new();
/// The hook thread's id while the hook is in.
static HOOK: Mutex<Option<u32>> = Mutex::new(None);

thread_local! {
    static HELD: RefCell<LockWatch> = RefCell::new(LockWatch::default());
}

/// Take the volume keys from Windows, or hand them back.
pub fn take_volume(on: bool) {
    VOLUME.store(on, Ordering::Relaxed);
    refresh();
}

/// `report` hears each new press of Caps Lock or Num Lock while [`watch_locks`] has them.
pub fn on_lock(report: impl Fn(Lock) + Send + Sync + 'static) {
    if REPORT_LOCK.set(Box::new(report)).is_err() {
        crate::log("lock keys: already reported");
    }
}

/// Watch Caps Lock and Num Lock, or stop.
pub fn watch_locks(on: bool) {
    LOCKS.store(on, Ordering::Relaxed);
    refresh();
}

/// The hook is in while either job wants it, and out when neither does.
fn refresh() {
    let wanted = VOLUME.load(Ordering::Relaxed) || LOCKS.load(Ordering::Relaxed);
    let mut hook = HOOK.lock().unwrap_or_else(|e| e.into_inner());
    match (wanted, *hook) {
        (true, None) => *hook = spawn_hook(),
        (false, Some(thread)) => {
            // SAFETY: posting to a thread of ours; it unhooks and ends on WM_QUIT.
            unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) }.log_err();
            *hook = None;
        }
        (true, Some(_)) | (false, None) => {}
    }
}

/// The hook's thread, once its hook is in, or `None` if it could not be installed.
fn spawn_hook() -> Option<u32> {
    let (ready, installed) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("breve-keys".into())
        .spawn(move || unsafe {
            let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_proc), None, 0) {
                Ok(hook) => hook,
                Err(err) => {
                    eprintln!("breve: no keyboard hook: {err}");
                    ready.send(None).log_err();
                    return;
                }
            };
            ready.send(Some(GetCurrentThreadId())).log_err();
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "says whether a character message was posted, not an error"
                )]
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            UnhookWindowsHookEx(hook).log_err();
        });
    spawned.ok()?;
    installed.recv().ok().flatten()
}

unsafe extern "system" fn key_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, `lparam` points at the key's KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let vk = VIRTUAL_KEY(info.vkCode as u16);
        let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if VOLUME.load(Ordering::Relaxed) && volume::heard(vk, down) {
            return LRESULT(1);
        }
        if LOCKS.load(Ordering::Relaxed) && !arrange::keeps(info) {
            lock_key(vk, down);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// The hook runs before Windows applies the key, so the lock's state now is the one the press
/// leaves behind, inverted.
fn lock_key(vk: VIRTUAL_KEY, down: bool) {
    let key = match vk {
        VK_CAPITAL => LockKey::Caps,
        VK_NUMLOCK => LockKey::Num,
        _ => return,
    };
    // SAFETY: reads a key's state; no pointers involved.
    let was_on = unsafe { GetKeyState(i32::from(vk.0)) } & 1 != 0;
    let lock = HELD.with(|held| held.borrow_mut().key(key, down, was_on));
    if let Some(lock) = lock
        && let Some(report) = REPORT_LOCK.get()
    {
        report(lock);
    }
}
