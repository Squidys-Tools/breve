//! The displays: where each is, and their changing, which GPUI hears on Linux; nothing extra yet.

use gpui::{App, DisplayId};
use gpui_platform_linux::layer_move;

use super::window::{physical_rect, scale};
use super::x11;
use crate::log::LogErr;
use model::float::Rect;

pub fn changes() -> async_channel::Receiver<()> {
    async_channel::bounded(1).1
}

/// Where the notch hangs, and the scale to draw it at.
pub fn primary_top_center() -> Option<((i32, i32), f32)> {
    let (_, scale) = super::window::primary_monitor()?;
    let top_center = super::window::monitor_top_center(super::HWND::default())?;
    Some((top_center, scale))
}

/// Every display GPUI knows, with its area in physical pixels and its scale. On Wayland both come
/// from the compositor, by the display's name: GPUI's bounds know neither a fractional scale nor,
/// on Sway, where the display is.
pub fn all(cx: &App) -> Vec<(Option<DisplayId>, Rect, f32)> {
    let named = match x11::on() {
        true => Vec::new(),
        false => gpui_glass::capture::displays()
            .log_err()
            .unwrap_or_default(),
    };
    let names = layer_move::display_names();
    let scale = scale();
    (cx.displays().into_iter())
        .map(|display| {
            let name = names.iter().find(|(id, _)| *id == display.id());
            let known = name.and_then(|(_, name)| named.iter().find(|known| known.name == *name));
            match known {
                Some(known) => (Some(display.id()), breves(known.area), known.scale),
                None => (Some(display.id()), physical_rect(display.bounds()), scale),
            }
        })
        .collect()
}

/// breve's own rectangle for one of the glass's.
fn breves(rect: gpui_glass::Rect) -> Rect {
    Rect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}
