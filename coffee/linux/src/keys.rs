//! Keys by the names a browser gives them, which is how Coffee knows them.

use smithay_client_toolkit::seat::keyboard::{KeyEvent, Keysym, Modifiers};

const COMMAND: u32 = 1;
const SHIFT: u32 = 2;
const ALT: u32 = 4;
const CONTROL: u32 = 8;

/// Control is also what Command is on a Mac.
pub fn bits(held: Modifiers) -> u32 {
    let pairs = [
        (held.ctrl, COMMAND | CONTROL),
        (held.logo, COMMAND),
        (held.shift, SHIFT),
        (held.alt, ALT),
    ];
    pairs
        .into_iter()
        .filter(|(down, _)| *down)
        .fold(0, |bits, (_, bit)| bits | bit)
}

/// The key, without what Shift makes of it.
pub fn name(event: &KeyEvent) -> Option<String> {
    let named = match event.keysym {
        Keysym::space => "space",
        Keysym::Return | Keysym::KP_Enter => "enter",
        Keysym::Tab | Keysym::ISO_Left_Tab => "tab",
        Keysym::BackSpace => "backspace",
        Keysym::Delete | Keysym::KP_Delete => "delete",
        Keysym::Escape => "escape",
        Keysym::Left | Keysym::KP_Left => "left",
        Keysym::Right | Keysym::KP_Right => "right",
        Keysym::Up | Keysym::KP_Up => "up",
        Keysym::Down | Keysym::KP_Down => "down",
        Keysym::Home | Keysym::KP_Home => "home",
        Keysym::End | Keysym::KP_End => "end",
        Keysym::Page_Up | Keysym::KP_Page_Up => "pageup",
        Keysym::Page_Down | Keysym::KP_Page_Down => "pagedown",
        keysym => return keysym.key_char().map(unshifted).map(String::from),
    };
    Some(named.to_owned())
}

/// The digit or mark a US keyboard has under `typed`, which is where breve's shortcuts are written for.
fn unshifted(typed: char) -> char {
    const ABOVE: &str = ")!@#$%^&*(_+{}|:\"<>?~";
    const BELOW: &str = "0123456789-=[]\\;',./`";
    let under = ABOVE
        .chars()
        .zip(BELOW.chars())
        .find(|(above, _)| *above == typed);
    under.map_or(typed.to_ascii_lowercase(), |(_, below)| below)
}
