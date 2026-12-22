//! Putting text into the app in front: typed as Unicode keystrokes, or, when it is long or has
//! lines, pasted, with what was on the clipboard put back after. A line break typed as Enter would
//! send the message in a chat; a pasted one doesn't. Everything goes in one `SendInput`, so what
//! the user types meanwhile can't land in the middle.

use std::time::Duration;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput, VIRTUAL_KEY, VK_BACK,
    VK_CONTROL, VK_INSERT, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RCONTROL,
    VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
};

use super::clipboard_hold;
use super::foreground_window;
use super::paste::class_name;
use model::paste_keys::{PasteKeys, paste_keys};

/// Text longer than this, in UTF-16 units, is pasted: some apps take keystrokes slowly.
const TYPED: usize = 200;
/// How long an app gets to take the paste before the caret is moved in it.
const PASTE: Duration = Duration::from_millis(120);
/// How long it then gets before the clipboard is given back. An app that is slower pastes that.
const GIVE_BACK: Duration = Duration::from_millis(400);

/// Backspace `delete` characters, put `text` in and step back `back` characters; whether it
/// went. A paste waits on the app: call from a worker thread.
pub(super) fn insert(delete: usize, text: &str, back: usize) -> bool {
    let mut keys = let_go();
    keys.extend(tap(VK_BACK, false).into_iter().cycle().take(2 * delete));
    let left = tap(VK_LEFT, true).into_iter().cycle().take(2 * back);
    if text.encode_utf16().count() <= TYPED && !text.chars().any(char::is_control) {
        keys.extend(typed(text));
        keys.extend(left);
        return send(&keys);
    }
    // First, so nothing is taken out if the clipboard can't be had.
    let Some(held) = clipboard_hold::hold(text) else {
        return false;
    };
    keys.extend(paste(&class_name(foreground_window())));
    let went = send(&keys);
    if went {
        std::thread::sleep(PASTE);
        send(&left.collect::<Vec<_>>());
        std::thread::sleep(GIVE_BACK);
    }
    held.give_back();
    went
}

pub(super) fn send(keys: &[INPUT]) -> bool {
    // SAFETY: plain key events, passed by slice with their true size.
    unsafe { SendInput(keys, size_of::<INPUT>() as i32) == keys.len() as u32 }
}

fn key(input: KEYBDINPUT) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: input },
    }
}

/// `extended`: one of the keys the keypad has a twin of, such as Insert and the arrows.
fn press(vk: VIRTUAL_KEY, extended: bool, up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    key(KEYBDINPUT {
        wVk: vk,
        dwFlags: flags,
        ..Default::default()
    })
}

fn tap(vk: VIRTUAL_KEY, extended: bool) -> [INPUT; 2] {
    [press(vk, extended, false), press(vk, extended, true)]
}

/// `text` as Unicode keystrokes.
pub(super) fn typed(text: &str) -> Vec<INPUT> {
    let unit = |unit: u16, up: KEYBD_EVENT_FLAGS| {
        key(KEYBDINPUT {
            wScan: unit,
            dwFlags: KEYEVENTF_UNICODE | up,
            ..Default::default()
        })
    };
    (text.encode_utf16())
        .flat_map(|code| {
            [
                unit(code, KEYBD_EVENT_FLAGS(0)),
                unit(code, KEYEVENTF_KEYUP),
            ]
        })
        .collect()
}

/// The keys that paste in a window of `class`: Shift+Insert in a terminal that reads Ctrl+V as a
/// control character, Ctrl+V elsewhere.
pub(super) fn paste(class: &str) -> [INPUT; 4] {
    let (modifier, vk, extended) = match paste_keys(class) {
        PasteKeys::CtrlV => (VK_CONTROL, VIRTUAL_KEY(b'V' as u16), false),
        PasteKeys::ShiftInsert => (VK_SHIFT, VK_INSERT, true),
    };
    let [down, up] = tap(vk, extended);
    [
        press(modifier, false, false),
        down,
        up,
        press(modifier, false, true),
    ]
}

/// Release the modifiers held now: a keyword ending in `!` has Shift down, which would make the
/// arrows select and Ctrl+V something else.
fn let_go() -> Vec<INPUT> {
    [
        (VK_LSHIFT, false),
        (VK_RSHIFT, false),
        (VK_LCONTROL, false),
        (VK_RCONTROL, true),
        (VK_LMENU, false),
        (VK_RMENU, true),
        (VK_LWIN, true),
        (VK_RWIN, true),
    ]
    .into_iter()
    // SAFETY: reads a key's state; no pointers involved.
    .filter(|(vk, _)| unsafe { GetAsyncKeyState(i32::from(vk.0)) } < 0)
    .map(|(vk, extended)| press(vk, extended, true))
    .collect()
}
