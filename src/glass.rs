//! breve's side of the glass behind its windows, which is GPUI's (`gpui_glass`, in breve's fork of
//! it): where a window is, and how far the notch reaches (docs/internals/glass.md).

use gpui_glass::Place;
use model::float::Rect;

use crate::{look, os};

/// How far the open notch can reach, in logical pixels: its Home page (the player over a row of
/// every kit) with its ears and the spring's overshoot, plus the margin the bevel bends in from
/// outside the edge.
pub(crate) const NOTCH_REACH: (f32, f32) = (1000.0, 400.0);

/// Where a window opens, on a display of `scale`: at `still`, if it stays there until it closes.
pub(crate) fn place(still: Option<Rect>, scale: f32) -> Place {
    let corner = still.map_or((0, 0), |still| ((still.left + still.right) / 2, still.top));
    Place {
        display: os::monitor_at(corner).map_or_else(Default::default, |(area, _)| desktop(area)),
        scale,
        still: still.filter(|_| look::lens().is_some()).map(desktop),
    }
}

/// The glass's own rectangle for one of breve's.
pub(crate) fn desktop(rect: Rect) -> gpui_glass::Rect {
    gpui_glass::Rect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}
