//! Windows that cover a whole display (Spotless's, Magnify's), sit in its middle, or stand on it with
//! the keyboard.

use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui::{Pixels, Point, WindowKind, px};

use super::window::{apply_focus_styles, move_window, window_kind, work_origin};
use super::{HWND, x11};
use model::float::Rect;

/// How a window that covers a whole output is made: a layer surface over everything, panels
/// included, that takes the keyboard from every other app for as long as it is up if `keyboard`.
/// Without a layer shell, a plain popup.
pub fn veil_kind(keyboard: bool) -> WindowKind {
    if x11::on() {
        return WindowKind::PopUp;
    }
    if keyboard {
        super::escape::step_aside();
    }
    WindowKind::LayerShell(LayerShellOptions {
        namespace: "breve-veil".into(),
        layer: Layer::Overlay,
        anchor: Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
        // -1: reach the edges whatever other surfaces have claimed.
        exclusive_zone: Some(px(-1.0)),
        keyboard_interactivity: if keyboard {
            KeyboardInteractivity::Exclusive
        } else {
            KeyboardInteractivity::None
        },
        ..Default::default()
    })
}

/// A window that takes the keyboard (Quick convert's menu, the Transform panel), `at` from the
/// display's top left. Not a menu's popup: it may open from a key or a file manager's menu, with
/// no click on breve to grab with.
pub fn free_kind(at: Point<Pixels>) -> WindowKind {
    if x11::on() {
        return WindowKind::PopUp;
    }
    let at = at - work_origin();
    WindowKind::LayerShell(LayerShellOptions {
        namespace: "breve".into(),
        layer: Layer::Overlay,
        anchor: Anchor::TOP | Anchor::LEFT,
        margin: Some((at.y, px(0.0), px(0.0), at.x)),
        // -1: from the display's corner, whatever bars it has.
        exclusive_zone: Some(px(-1.0)),
        keyboard_interactivity: KeyboardInteractivity::OnDemand,
        ..Default::default()
    })
}

/// A panel in the middle of the screen (the window switcher), which never takes the keyboard. With
/// no anchor the compositor centres it, and keeps it centred as it grows.
pub fn panel_kind(at: Point<Pixels>) -> WindowKind {
    if x11::on() {
        return window_kind(false, at, false);
    }
    WindowKind::LayerShell(LayerShellOptions {
        namespace: "breve".into(),
        layer: Layer::Overlay,
        anchor: Anchor::empty(),
        // -1: centred on the whole output, whatever bars it has, which is where its lens reads.
        exclusive_zone: Some(px(-1.0)),
        keyboard_interactivity: KeyboardInteractivity::None,
        ..Default::default()
    })
}

/// Give a veil its place and the keyboard on X11, where no window manager does; on Wayland the
/// compositor sizes it to its output.
pub fn place_veil(hwnd: HWND, area: Rect, focus: bool) {
    if !x11::on() {
        return;
    }
    move_window(
        hwnd,
        area.left,
        area.top,
        area.right - area.left,
        area.bottom - area.top,
        true,
    );
    if focus {
        apply_focus_styles(hwnd);
    }
}
