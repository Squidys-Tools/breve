//! Cutting a window's clicks to the shape it draws: its input region, on Wayland and X11 alike.

use gpui::{Bounds, point, px, size};

use super::window::{is_island, later, xid};
use super::{HWND, x11};

/// What part of a window takes drawing and clicks.
#[expect(
    dead_code,
    reason = "an input region is rectangles; the rounding and ears are drawn see-through"
)]
pub enum Clip {
    Nothing,
    Everything,
    Rounded {
        left: i32,
        top: i32,
        width: i32,
        height: i32,
        radius: i32,
    },
    Column {
        width: i32,
        height: i32,
        tops: Vec<i32>,
        radius: i32,
    },
    Notch {
        width: i32,
        height: i32,
        ear_slot: i32,
        ear: i32,
        radius: i32,
        capsule: Option<Capsule>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capsule {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// The clip's shape as the window's input region, in rectangles: the notch's ears and rounded
/// corners are drawn see-through by GPUI, so only clicks need cutting.
pub fn set_clip(hwnd: HWND, clip: Clip) {
    let region = input_region(hwnd, clip);
    later(hwnd, move |window, _| {
        if x11::on() {
            return x11::set_input(xid(hwnd), region.as_deref());
        }
        let scale = window.scale_factor();
        let logical = |v: i32| px(v as f32 / scale);
        let rects = region.map(|region| {
            (region.into_iter())
                .map(|(left, top, width, height)| {
                    Bounds::new(
                        point(logical(left), logical(top)),
                        size(logical(width), logical(height)),
                    )
                })
                .collect::<Vec<_>>()
        });
        window.set_input_region(rects.as_deref());
    });
}

/// The clip's input region, physical (left, top, width, height); `None` is the whole window.
fn input_region(hwnd: HWND, clip: Clip) -> Option<Vec<(i32, i32, i32, i32)>> {
    match clip {
        // The folded island keeps its row at the top of the screen to catch the pointer.
        Clip::Nothing if is_island(hwnd) => None,
        Clip::Nothing => Some(Vec::new()),
        Clip::Everything => None,
        Clip::Rounded {
            left,
            top,
            width,
            height,
            ..
        } => Some(vec![(left, top, width, height)]),
        Clip::Column { width, height, .. } => Some(vec![(0, 0, width, height)]),
        Clip::Notch {
            width,
            height,
            ear_slot,
            capsule,
            ..
        } => {
            let mut region = vec![(ear_slot, 0, width - 2 * ear_slot, height)];
            if let Some(capsule) = capsule {
                region.push((capsule.left, capsule.top, capsule.width, capsule.height));
            }
            Some(region)
        }
    }
}
