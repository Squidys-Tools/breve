//! Global shortcuts. Each slot is registered on a thread of its own while its feature is on,
//! so off leaves nothing running; Windows posts each press to that thread's queue. Recording a
//! new one is a low-level keyboard hook, installed only while the settings page waits for the
//! keys: the island never has the keyboard, so the keys are read on their way to the app in
//! front and kept from it (`model::hotkey::Recorder`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey,
    UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, MSG,
    PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_HOTKEY,
    WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
};

use crate::log::LogErr;
use model::hotkey::{Heard, Hotkey, Recorder};

/// A global shortcut one feature owns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    QuickConvert,
    Launcher,
    Emoji,
    Magnify,
    CopyText,
}

impl Slot {
    fn at(self) -> usize {
        match self {
            Slot::QuickConvert => 0,
            Slot::Launcher => 1,
            Slot::Magnify => 2,
            Slot::Emoji => 3,
            Slot::CopyText => 4,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Slot::QuickConvert => "Quick convert",
            Slot::Launcher => "launcher",
            Slot::Emoji => "emoji picker",
            Slot::Magnify => "Magnify",
            Slot::CopyText => "Copy text",
        }
    }

    fn thread(self) -> &'static str {
        match self {
            Slot::QuickConvert => "breve-quick-convert-hotkey",
            Slot::Launcher => "breve-launcher-hotkey",
            Slot::Emoji => "breve-emoji-hotkey",
            Slot::Magnify => "breve-magnify-hotkey",
            Slot::CopyText => "breve-copy-text-hotkey",
        }
    }
}

/// Each slot's registering thread's id, while there is one.
static ARMED: Mutex<[Option<u32>; 5]> = Mutex::new([None; 5]);
/// Each slot's last registration was refused: another app has the keys.
static TAKEN: [AtomicBool; 5] = [const { AtomicBool::new(false) }; 5];
/// The recording hook's thread, its recorder, and where what it hears goes.
static RECORDING: Mutex<Option<u32>> = Mutex::new(None);
static RECORDER: Mutex<Option<Recorder>> = Mutex::new(None);
static HEARD: OnceLock<async_channel::Sender<Heard>> = OnceLock::new();

/// Whether the shortcut asked for last in `slot` was refused because another app has it.
pub fn taken(slot: Slot) -> bool {
    TAKEN[slot.at()].load(Ordering::Relaxed)
}

/// Register `hotkey` for `slot` on a thread of its own, calling `pressed` there on each press,
/// in place of one registered before; `None` unregisters it and ends the thread. Returns once
/// Windows has answered, so [`taken`] is up to date.
pub fn arm(slot: Slot, hotkey: Option<Hotkey>, pressed: fn()) {
    let mut armed = ARMED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(thread) = armed[slot.at()].take() {
        quit(thread);
    }
    TAKEN[slot.at()].store(false, Ordering::Relaxed);
    let Some(hotkey) = hotkey else {
        return;
    };
    let (ready, answered) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name(slot.thread().into())
        .spawn(move || run(hotkey, pressed, ready));
    if let Err(err) = spawned {
        eprintln!("breve: no {} shortcut: {err}", slot.name());
        return;
    }
    if let Ok((thread, registered)) = answered.recv() {
        TAKEN[slot.at()].store(!registered, Ordering::Relaxed);
        armed[slot.at()] = registered.then_some(thread);
    }
}

fn run(hotkey: Hotkey, pressed: fn(), ready: mpsc::Sender<(u32, bool)>) {
    let mods = hotkey.mods;
    let flag = |on: bool, modifier: HOT_KEY_MODIFIERS| if on { modifier.0 } else { 0 };
    let modifiers = HOT_KEY_MODIFIERS(
        MOD_NOREPEAT.0
            | flag(mods.ctrl, MOD_CONTROL)
            | flag(mods.alt, MOD_ALT)
            | flag(mods.shift, MOD_SHIFT)
            | flag(mods.win, MOD_WIN),
    );
    // SAFETY: a thread-wide hotkey (no window), posted to this thread's queue and unregistered
    // before the thread ends.
    unsafe {
        let registered = RegisterHotKey(None, 1, modifiers, hotkey.key);
        if let Err(err) = &registered {
            eprintln!("breve: {hotkey} is taken by another app: {err}");
        }
        ready
            .send((GetCurrentThreadId(), registered.is_ok()))
            .log_err();
        if registered.is_err() {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY {
                pressed();
            }
            DispatchMessageW(&msg);
        }
        UnregisterHotKey(None, 1).log_err();
    }
}

fn quit(thread: u32) {
    // SAFETY: posting to a thread of ours; it ends its loop on WM_QUIT.
    unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) }.log_err();
}

/// What the recording hook hears: each refused press, and how it ended.
pub fn heard() -> async_channel::Receiver<Heard> {
    let (tx, rx) = async_channel::unbounded();
    HEARD.set(tx).log_err();
    rx
}

/// Start recording the next shortcut pressed, or stop: a recording ends by itself once it has one
/// and every key it kept is up.
pub fn record(on: bool) {
    let mut recording = RECORDING.lock().unwrap_or_else(|e| e.into_inner());
    match (on, *recording) {
        (true, None) => *recording = spawn_recorder(),
        (false, Some(thread)) => {
            quit(thread);
            *recording = None;
        }
        (true, Some(_)) | (false, None) => {}
    }
}

fn spawn_recorder() -> Option<u32> {
    *RECORDER.lock().unwrap_or_else(|e| e.into_inner()) = Some(Recorder::default());
    let (ready, installed) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("breve-record-shortcut".into())
        .spawn(move || unsafe {
            let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_proc), None, 0) {
                Ok(hook) => hook,
                Err(err) => {
                    eprintln!("breve: could not record a shortcut: {err}");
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
            let mut recording = RECORDING.lock().unwrap_or_else(|e| e.into_inner());
            if *recording == Some(GetCurrentThreadId()) {
                *recording = None;
            }
        });
    spawned.ok()?;
    installed.recv().ok().flatten()
}

unsafe extern "system" fn key_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, `lparam` points at the key's KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let message = wparam.0 as u32;
        let down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
        let mut recorder = RECORDER.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(recorder) = recorder.as_mut() {
            let heard = recorder.key(info.vkCode, down);
            if (heard.refused.is_some() || heard.recorded.is_some())
                && let Some(sender) = HEARD.get()
            {
                sender.try_send(heard).log_err();
            }
            if recorder.finished() {
                // SAFETY: this hook's own thread, which unhooks once its loop ends.
                unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_QUIT, WPARAM(0), LPARAM(0)) }
                    .log_err();
            }
            if heard.keep {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}
