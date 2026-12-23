//! Arranging windows on Linux: on X11 by breve itself ([`x11`]), on KDE's Wayland by a script KWin
//! runs for it ([`kwin`]). Elsewhere Wayland lets no app move another's window, so there the kit
//! hears nothing.

mod kwin;
mod x11;

use std::path::PathBuf;
use std::sync::OnceLock;

use gpui::App;
use image::RgbaImage;

use crate::log::LogErr;
use crate::os;
use crate::veil::Display;
use model::arrange::{Heard, Placement, Trigger, Window};
use model::float::Rect;

pub(in crate::os) use kwin::{key, lost, modifiers};

type Channel = (async_channel::Sender<Heard>, async_channel::Receiver<Heard>);

static HEARD: OnceLock<Channel> = OnceLock::new();

/// The window to arrange, and its app's icon file.
pub struct Front {
    pub window: Window,
    pub exe: Option<PathBuf>,
}

fn channel() -> &'static Channel {
    HEARD.get_or_init(async_channel::unbounded)
}

/// What each key meant.
pub fn heard() -> async_channel::Receiver<Heard> {
    channel().1.clone()
}

fn tell(heard: Heard) {
    channel().0.try_send(heard).log_err();
}

/// Listen for `trigger` held, or stop.
pub fn listen(trigger: Option<Trigger>) {
    if os::x11::on() {
        x11::listen(trigger);
    } else {
        kwin::listen(trigger.is_some());
    }
}

/// Whether the key to hold is breve's to choose. KWin's is changed in KDE's own shortcut settings.
pub fn chooses_key() -> bool {
    os::x11::on()
}

/// The window in front, if it can be arranged: an ordinary one, not fullscreen.
pub fn front() -> Option<Front> {
    match os::x11::on() {
        true => x11::front(),
        false => kwin::front(),
    }
}

/// `front`'s icon, `size` pixels square: the window's own, else its app's.
pub fn icon(front: &Front, size: i32) -> Option<RgbaImage> {
    let own = os::x11::on().then(|| x11::icon(front, size)).flatten();
    own.or_else(|| os::thumbnail::file(front.exe.as_deref()?, size))
}

/// Every screen, in the pixels [`front`]'s window is told in.
pub fn displays(cx: &App) -> Vec<Display> {
    match os::x11::on() {
        true => x11::displays(cx),
        false => kwin::displays(),
    }
}

/// Where the pointer was as the key went down, or is now.
pub fn pointer() -> Option<(i32, i32)> {
    match os::x11::on() {
        true => os::cursor_monitor().map(|(at, _, _)| at),
        false => kwin::pointer(),
    }
}

/// Whether a see-through window is: without a compositor it is drawn black.
pub fn sees_through() -> bool {
    !os::x11::on() || x11::sees_through()
}

/// The part of `area` the desktop's panels leave free.
pub fn work_area(area: Rect) -> Rect {
    match os::x11::on() {
        true => x11::work_area(area),
        false => kwin::work_area(area),
    }
}

/// Put window `id` at `to`, on a thread of its own, since the desktop takes a moment.
pub fn place(id: usize, to: Placement) {
    (std::thread::Builder::new().name("breve-arrange-place".into()))
        .spawn(move || match os::x11::on() {
            true => x11::place(id, to),
            false => kwin::place(id, to),
        })
        .log_err();
}

/// No desktop is asked for its accent colour yet.
pub fn accent() -> Option<u32> {
    None
}
