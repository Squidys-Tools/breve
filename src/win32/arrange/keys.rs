//! The held key, and those pressed with it, read by a low-level keyboard hook installed while the
//! kit is on. The rules are `model::arrange::Keys`. A press the hook took that turned out to be
//! plain typing is pressed again, marked so that the hook lets it by.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_BACK, VK_CAPITAL, VK_DOWN, VK_ESCAPE, VK_LEFT,
    VK_LSHIFT, VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RSHIFT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, MSG,
    PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN,
    WM_QUIT, WM_SYSKEYDOWN,
};

use super::place;
use crate::log::LogErr;
use model::arrange::{Heard, Key, Keys, Side, Trigger};

/// Marks the presses breve makes up for: "brev".
const OURS: usize = 0x6272_6576;

type Channel = (async_channel::Sender<Heard>, async_channel::Receiver<Heard>);

static HEARD: OnceLock<Channel> = OnceLock::new();
/// The hook thread's id while the kit is on.
static HOOK: Mutex<Option<u32>> = Mutex::new(None);
/// Only the hook's thread changes it, besides [`listen`].
static KEYS: Mutex<Option<(Trigger, Keys)>> = Mutex::new(None);
static KEEPS_CAPS: AtomicBool = AtomicBool::new(false);

fn channel() -> &'static Channel {
    HEARD.get_or_init(async_channel::unbounded)
}

/// What each key meant.
pub fn heard() -> async_channel::Receiver<Heard> {
    channel().1.clone()
}

/// Listen for `trigger` held, or stop.
pub fn listen(trigger: Option<Trigger>) {
    channel();
    *KEYS.lock().unwrap_or_else(|e| e.into_inner()) =
        trigger.map(|trigger| (trigger, Keys::new(trigger)));
    KEEPS_CAPS.store(trigger == Some(Trigger::CapsLock), Ordering::Relaxed);
    let mut hook = HOOK.lock().unwrap_or_else(|e| e.into_inner());
    match (trigger, *hook) {
        (Some(_), None) => *hook = spawn_hook(),
        (None, Some(thread)) => {
            // SAFETY: posting to a thread of ours; it unhooks and ends on WM_QUIT.
            unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) }.log_err();
            *hook = None;
        }
        (Some(_), Some(_)) | (None, None) => {}
    }
}

/// Whether this Caps Lock press never reaches Windows, for the lock HUD's hook, which may run
/// first.
pub(in crate::os) fn keeps(key: &KBDLLHOOKSTRUCT) -> bool {
    KEEPS_CAPS.load(Ordering::Relaxed)
        && VIRTUAL_KEY(key.vkCode as u16) == VK_CAPITAL
        && key.dwExtraInfo != OURS
        && place::window_in_front().is_some()
}

fn spawn_hook() -> Option<u32> {
    let (ready, installed) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("breve-arrange-keys".into())
        .spawn(move || unsafe {
            let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_proc), None, 0) {
                Ok(hook) => hook,
                Err(err) => {
                    eprintln!("breve: could not watch for the arranging key: {err}");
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
    spawned.ok()?;
    installed.recv().ok().flatten()
}

fn key_of(vk: u32, trigger: Trigger) -> Key {
    let held = match trigger {
        Trigger::CapsLock => VK_CAPITAL,
        Trigger::RightCtrl => VK_RCONTROL,
    };
    match VIRTUAL_KEY(vk as u16) {
        vk if vk == held => Key::Trigger,
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => Key::Shift,
        VK_LEFT => Key::Arrow(Side::Left),
        VK_UP => Key::Arrow(Side::Up),
        VK_RIGHT => Key::Arrow(Side::Right),
        VK_DOWN => Key::Arrow(Side::Down),
        VK_SPACE => Key::Space,
        VK_RETURN => Key::Enter,
        VK_BACK => Key::Backspace,
        VK_TAB => Key::Tab,
        VK_ESCAPE => Key::Escape,
        _ => Key::Other,
    }
}

fn input(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: OURS,
            },
        },
    }
}

/// Tap Caps Lock, then press `after`, the key that showed it was typing.
fn tap(after: Option<&KBDLLHOOKSTRUCT>) {
    // Its scan code, for apps that read those.
    const CAPS: u16 = 0x3a;
    let mut inputs = vec![
        input(VK_CAPITAL, CAPS, KEYBD_EVENT_FLAGS(0)),
        input(VK_CAPITAL, CAPS, KEYEVENTF_KEYUP),
    ];
    if let Some(key) = after {
        let extended = key.flags.contains(LLKHF_EXTENDED);
        let flags = if extended {
            KEYEVENTF_EXTENDEDKEY
        } else {
            KEYBD_EVENT_FLAGS(0)
        };
        inputs.push(input(
            VIRTUAL_KEY(key.vkCode as u16),
            key.scanCode as u16,
            flags,
        ));
    }
    // SAFETY: plain keyboard inputs.
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

unsafe extern "system" fn key_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, `lparam` points at the key's KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        // A stuck lock passes every key: the hook must never hold the keyboard.
        if info.dwExtraInfo != OURS
            && let Ok(mut keys) = KEYS.try_lock()
            && let Some((trigger, keys)) = keys.as_mut()
        {
            let key = key_of(info.vkCode, *trigger);
            let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let verdict = keys.key(key, down, Instant::now(), || {
                place::window_in_front().is_some()
            });
            if let Some(heard) = verdict.heard {
                channel().0.try_send(heard).log_err();
            }
            if verdict.tap {
                tap((key != Key::Trigger).then_some(info));
            }
            if verdict.take {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}
