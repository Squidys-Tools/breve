//! Small text that lies on the glass, whatever window is behind it: white, with a soft dark glow
//! behind the words alone, so they read over a white window while the glass round them stays as
//! clear. Over a dark one the glow can't be seen.

use gpui::{BoxShadow, Div, SharedString, div, hsla, point, prelude::*, px};

/// How dark the glow is in its middle, how softly it ends, and how far inside the line it starts.
const GLOW: f32 = 0.85;
const SOFT: f32 = 12.0;
const SPREAD: f32 = 5.0;
const INSET: (f32, f32) = (3.0, 6.0);

/// One line of small text, as wide as its words and cut short where they don't fit. The style is its
/// parent's. The glow reaches the line above, so draw that one after it (`flex_col_reverse`).
pub(crate) fn line(text: impl Into<SharedString>) -> Div {
    let glow = div()
        .absolute()
        .left(px(INSET.0))
        .right(px(INSET.0))
        .top(px(INSET.1))
        .bottom(px(INSET.1))
        .rounded_full()
        .shadow(vec![BoxShadow {
            color: hsla(0.0, 0.0, 0.0, GLOW),
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(SOFT),
            spread_radius: px(SPREAD),
            inset: false,
        }]);
    div()
        .relative()
        .min_w_0()
        .max_w_full()
        .child(glow)
        .child(div().relative().truncate().child(text.into()))
}
