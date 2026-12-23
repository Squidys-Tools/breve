//! Global shortcuts. Each slot is registered on a thread of its own while its feature is on, and
//! the launcher entries' together on another, so off leaves nothing running; Windows posts each press to that thread's queue. Recording a
//! new one is a low-level keyboard hook, installed only while the settings page waits for the
//! keys: the island never has the keyboard, so the keys are read on their way to the app in
//! front and kept from it (`model::hotkey::Recorder`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::thread::JoinHandle;

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
    RegisterHotKey, UnregisterHotKey, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, MSG,
    PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_HOTKEY,
    WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
};

use crate::log::LogErr;
use model::hotkey::{Heard, Hotkey, Mods, Recorder};
use model::launcher::bindings::Bound;

/// A global shortcut one feature owns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    QuickConvert,
    Launcher,
    Emoji,
    Magnify,
    CopyText,
    Sound,
}

impl Slot {
    fn at(self) -> usize {
        match self {
            Slot::QuickConvert => 0,
            Slot::Launcher => 1,
            Slot::Magnify => 2,
            Slot::Emoji => 3,
            Slot::CopyText => 4,
            Slot::Sound => 5,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Slot::QuickConvert => "Quick convert",
            Slot::Launcher => "launcher",
            Slot::Emoji => "emoji picker",
            Slot::Magnify => "Magnify",
            Slot::CopyText => "Copy text",
            Slot::Sound => "sound switcher",
        }
    }

    fn thread(self) -> &'static str {
        match self {
            Slot::QuickConvert => "breve-quick-convert-hotkey",
            Slot::Launcher => "breve-launcher-hotkey",
            Slot::Emoji => "breve-emoji-hotkey",
            Slot::Magnify => "breve-magnify-hotkey",
            Slot::CopyText => "breve-copy-text-hotkey",
            Slot::Sound => "breve-sound-hotkey",
        }
    }
}

/// Each slot's registering thread's id, while there is one.
static ARMED: Mutex<[Option<u32>; 6]> = Mutex::new([None; 6]);
/// Each slot's last registration was refused: another app has the keys.
static TAKEN: [AtomicBool; 6] = [const { AtomicBool::new(false) }; 6];
/// The thread the launcher entries' shortcuts are registered on, while there are any.
static ENTRIES: Mutex<Option<(u32, JoinHandle<()>)>> = Mutex::new(None);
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
        .spawn(move || run(&[hotkey], |_| pressed(), &ready));
    if let Err(err) = spawned {
        eprintln!("breve: no {} shortcut: {err}", slot.name());
        return;
    }
    if let Ok((thread, registered)) = answered.recv() {
        let registered = registered.contains(&true);
        TAKEN[slot.at()].store(!registered, Ordering::Relaxed);
        armed[slot.at()] = registered.then_some(thread);
    }
}

/// Whether every one of `mods` is held down now.
pub fn held(mods: Mods) -> Option<bool> {
    // SAFETY: reads a key's state; no pointers involved.
    let down = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0;
    Some(
        (!mods.ctrl || down(VK_CONTROL))
            && (!mods.alt || down(VK_MENU))
            && (!mods.shift || down(VK_SHIFT))
            && (!mods.win || down(VK_LWIN) || down(VK_RWIN)),
    )
}

/// Windows gives any app shortcuts.
pub fn offered() -> bool {
    true
}

/// Register a shortcut for each of the launcher's `entries` on one thread, in place of those
/// registered before, calling `pressed` there with an entry's id on each press. Returns the
/// entries whose keys another app has.
pub fn arm_entries(entries: &[Bound], pressed: impl Fn(&str) + Send + 'static) -> Vec<String> {
    let mut armed = ENTRIES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((thread, running)) = armed.take() {
        quit(thread);
        // Its keys are free only once it has ended.
        running.join().log_err();
    }
    if entries.is_empty() {
        return Vec::new();
    }
    let ids: Vec<String> = entries.iter().map(|entry| entry.id.clone()).collect();
    let hotkeys: Vec<Hotkey> = entries.iter().map(|entry| entry.hotkey).collect();
    let (ready, answered) = mpsc::channel();
    let names = ids.clone();
    let spawned = std::thread::Builder::new()
        .name("breve-entry-hotkeys".into())
        .spawn(move || {
            let pressed = |at: usize| {
                if let Some(id) = names.get(at) {
                    pressed(id);
                }
            };
            run(&hotkeys, pressed, &ready);
        });
    let Some(running) = spawned.log_err() else {
        return ids;
    };
    let Ok((thread, registered)) = answered.recv() else {
        return ids;
    };
    if registered.contains(&true) {
        *armed = Some((thread, running));
    }
    (ids.into_iter().zip(registered))
        .filter(|(_, registered)| !registered)
        .map(|(id, _)| id)
        .collect()
}

/// Register `hotkeys` on this thread, answer `ready` with which Windows gave, and call `pressed`
/// with a press's place among them until told to quit. Ends at once if it gave none.
fn run(hotkeys: &[Hotkey], pressed: impl Fn(usize), ready: &mpsc::Sender<(u32, Vec<bool>)>) {
    let registered: Vec<bool> = (hotkeys.iter().enumerate())
        .map(|(at, hotkey)| register(at, *hotkey))
        .collect();
    let any = registered.contains(&true);
    // SAFETY: only this thread's own queue is read, and what it registered is unregistered before
    // it ends.
    unsafe {
        let given = registered.clone();
        ready.send((GetCurrentThreadId(), registered)).log_err();
        if !any {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY {
                pressed(msg.wParam.0.wrapping_sub(1));
            }
            DispatchMessageW(&msg);
        }
        for at in (0..given.len()).filter(|at| given[*at]) {
            UnregisterHotKey(None, id(at)).log_err();
        }
    }
}

/// What Windows calls the thread's hotkey at this place.
fn id(at: usize) -> i32 {
    at as i32 + 1
}

/// Register `hotkey` for this thread's queue (no window); false if another app has it.
fn register(at: usize, hotkey: Hotkey) -> bool {
    let mods = hotkey.mods;
    let flag = |on: bool, modifier: HOT_KEY_MODIFIERS| if on { modifier.0 } else { 0 };
    let modifiers = HOT_KEY_MODIFIERS(
        MOD_NOREPEAT.0
            | flag(mods.ctrl, MOD_CONTROL)
            | flag(mods.alt, MOD_ALT)
            | flag(mods.shift, MOD_SHIFT)
            | flag(mods.win, MOD_WIN),
    );
    // SAFETY: a plain call; the caller unregisters it.
    let registered = unsafe { RegisterHotKey(None, id(at), modifiers, hotkey.key) };
    if let Err(err) = &registered {
        eprintln!("breve: {hotkey} is taken by another app: {err}");
    }
    registered.is_ok()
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
/// and every key it kept is up. Started again before then, it goes on with the keys still down.
pub fn record(on: bool) {
    let mut recording = RECORDING.lock().unwrap_or_else(|e| e.into_inner());
    match (on, *recording) {
        (true, None) => *recording = spawn_recorder(),
        (false, Some(thread)) => {
            quit(thread);
            *recording = None;
        }
        (true, Some(_)) => {
            let mut recorder = RECORDER.lock().unwrap_or_else(|e| e.into_inner());
            match recorder.as_mut() {
                Some(recorder) => recorder.again(),
                // It is ending: its thread has only to unhook.
                None => {
                    drop(recorder);
                    *recording = spawn_recorder();
                }
            }
        }
        (false, None) => {}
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
        let mut slot = RECORDER.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(recorder) = slot.as_mut() {
            let heard = recorder.key(info.vkCode, down);
            if (heard.refused.is_some() || heard.recorded.is_some())
                && let Some(sender) = HEARD.get()
            {
                sender.try_send(heard).log_err();
            }
            if recorder.finished() {
                *slot = None;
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
