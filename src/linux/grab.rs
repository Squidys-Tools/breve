//! Moving a window with the pointer: GPUI's own window move, which `vendor/gpui_platform_linux`
//! makes work for layer surfaces and override-redirect windows.

use gpui::{InteractiveElement, MouseButton};

use super::HWND;
use super::window::later;

/// `element` moves its window when pressed and dragged. As with a caption on Windows, the press
/// goes no further: what is under the stash's handle would start a drag of its own.
pub fn handle<E: InteractiveElement>(element: E) -> E {
    element.on_mouse_down(MouseButton::Left, |_, window, cx| {
        cx.stop_propagation();
        window.start_window_move();
    })
}

/// If the left button is still held, let `hwnd` be moved by it from where the pointer is, though
/// it went down on another window.
pub fn move_with_pointer(hwnd: HWND) {
    later(hwnd, |window, _| window.start_window_move());
}
