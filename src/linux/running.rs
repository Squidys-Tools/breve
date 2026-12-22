//! Which app each open window belongs to, for the launcher's shortcuts, which bring an app's
//! window forward instead of opening it twice. Known where the compositor lists windows
//! (`toplevels`), each by its app id, which is its desktop file's name.

use super::toplevels;
use model::launcher::running::Open;

/// The windows to switch to, most recently used first.
pub fn windows() -> Vec<Open> {
    if !toplevels::lists_windows() {
        return Vec::new();
    }
    toplevels::list(|window| Open {
        id: window.id,
        program: None,
        app: Some(format!("{}.desktop", window.app_id())),
    })
}

/// The one of them in front: Wayland names no window but breve's own, so the last one used.
pub fn front(windows: &[Open], _previous: usize) -> Option<usize> {
    windows.first().map(|window| window.id)
}

pub fn bring_forward(id: usize) {
    toplevels::activate(id);
}
