//! Alt+Tab, read by a low-level keyboard hook installed while the switcher is on. It takes Tab
//! only while Alt is held, so Windows' own switcher never opens, and the arrows, Enter and Escape
//! only while ours is open; every other key passes. The rules are `model::switcher::Keys`.

use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_DOWN,
    VK_ESCAPE, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_MENU, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT,
    VK_SHIFT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, MSG,
    PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN,
    WM_QUIT, WM_SYSKEYDOWN,
};

use super::snaps;
use crate::log::LogErr;
use model::switcher::{Heard, Key, Keys};

/// A key no keyboard sends, pressed when Tab is first taken: Alt then lets go after a key, so
/// the app in front doesn't take its release as a tap that opens its menu bar.
const MASK: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

type Channel = (async_channel::Sender<Heard>, async_channel::Receiver<Heard>);

static HEARD: OnceLock<Channel> = OnceLock::new();
/// The hook thread's id while the switcher is on.
static HOOK: Mutex<Option<u32>> = Mutex::new(None);
/// Only the hook's thread changes it, besides [`closed`].
static KEYS: Mutex<Keys> = Mutex::new(Keys::new());

fn channel() -> &'static Channel {
    HEARD.get_or_init(async_channel::unbounded)
}

/// What each key taken meant.
pub fn heard() -> async_channel::Receiver<Heard> {
    channel().1.clone()
}

/// Listen for Alt+Tab, or stop.
pub fn listen(on: bool) {
    let mut hook = HOOK.lock().unwrap_or_else(|e| e.into_inner());
    match (on, *hook) {
        (true, None) => *hook = spawn_hook(),
        (false, Some(thread)) => {
            // SAFETY: posting to a thread of ours; it unhooks and ends on WM_QUIT.
            unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) }.log_err();
            *hook = None;
        }
        (true, Some(_)) | (false, None) => {}
    }
}

/// Open the switcher, or step it if it is open, as Alt+Tab does. Without Alt held it stays up
/// until Enter, Escape or a click.
pub fn asked(back: bool) {
    let heard = KEYS.lock().unwrap_or_else(|e| e.into_inner()).asked(back);
    channel().0.try_send(heard).log_err();
}

/// The switcher closed without a key (a click on a card): letting go of Alt switches to nothing.
pub fn closed() {
    KEYS.lock().unwrap_or_else(|e| e.into_inner()).closed();
}

fn spawn_hook() -> Option<u32> {
    let (ready, installed) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("breve-switcher-keys".into())
        .spawn(move || unsafe {
            *KEYS.lock().unwrap_or_else(|e| e.into_inner()) = Keys::new();
            let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_proc), None, 0) {
                Ok(hook) => hook,
                Err(err) => {
                    eprintln!("breve: could not watch for Alt+Tab: {err}");
                    ready.send(None).log_err();
                    return;
                }
            };
            let snapping = snaps::watch();
            ready.send(Some(GetCurrentThreadId())).log_err();
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                DispatchMessageW(&msg);
            }
            snaps::unwatch(snapping);
            UnhookWindowsHookEx(hook).log_err();
        });
    spawned.ok()?;
    installed.recv().ok().flatten()
}

fn key_of(vk: u32) -> Key {
    match VIRTUAL_KEY(vk as u16) {
        VK_MENU | VK_LMENU | VK_RMENU => Key::Alt,
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => Key::Shift,
        VK_TAB => Key::Tab,
        VK_ESCAPE => Key::Escape,
        VK_RETURN => Key::Enter,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        _ => Key::Other,
    }
}

fn mask_alt() {
    let input = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: MASK,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let inputs = [input(Default::default()), input(KEYEVENTF_KEYUP)];
    // SAFETY: two plain keyboard inputs.
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

unsafe extern "system" fn key_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32
        && let Some((sender, _)) = HEARD.get()
        // A stuck lock passes every key: the hook must never hold the keyboard.
        && let Ok(mut keys) = KEYS.try_lock()
    {
        // SAFETY: for HC_ACTION, `lparam` points at the key's KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let verdict = keys.key(key_of(info.vkCode), down);
        drop(keys);
        if let Some(heard) = verdict.heard {
            if let Heard::Open { .. } = heard {
                mask_alt();
            }
            sender.try_send(heard).log_err();
        }
        if verdict.take {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}
