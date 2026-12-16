//! The open notch's player's own buttons: the media keys, the app switch and the float button. A press on
//! any is not a press on a chip, nor the start of a pull.

use gpui::{
    ClickEvent, Context, Div, FontWeight, MouseButton, MouseDownEvent, Stateful, div, prelude::*,
    px, rgb, rgba,
};

use super::parts::{DIM, GLYPH};
use super::session as media;
use super::{BUTTON, Effect};
use crate::icons::{self, Icon};
use crate::{Island, log};

/// The app's name beside the buttons, at most as wide as the room left of them: less when
/// shuffle and repeat widen the row.
const SOURCE_WIDTH: f32 = 96.0;
const NARROW_SOURCE_WIDTH: f32 = 60.0;

/// A media button in the open notch: pressing it is not a press on a chip, nor the start of a pull.
pub(super) fn pressing(
    button: Stateful<Div>,
    enabled: bool,
    cx: &mut Context<Island>,
) -> Stateful<Div> {
    if !enabled {
        return button;
    }
    button.on_mouse_down(
        MouseButton::Left,
        cx.listener(|island, _: &MouseDownEvent, _window, cx| {
            island.update_media(cx, |_, _, _| Some(Effect::Pressed));
            cx.stop_propagation();
        }),
    )
}

/// The app playing, beside the buttons while another app has a session too: a click shows the
/// next one. `narrow` beside shuffle and repeat.
pub(super) fn switch(
    app: &str,
    narrow: bool,
    cx: &mut Context<Island>,
) -> impl IntoElement + use<> {
    let width = if narrow {
        NARROW_SOURCE_WIDTH
    } else {
        SOURCE_WIDTH
    };
    let button = div()
        .id("media-source")
        .absolute()
        .left_0()
        .top_0()
        .h(px(BUTTON.1))
        .max_w(px(width))
        .px(px(8.0))
        .rounded(px(10.0))
        .flex()
        .items_center()
        .text_size(px(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgba(DIM))
        .cursor_pointer()
        .hover(|style| style.bg(rgba(0xffffff14)).text_color(rgb(GLYPH)))
        .on_click(|_: &ClickEvent, _window, cx| {
            cx.stop_propagation();
            log("media switch");
            media::switch();
        })
        .child(
            div()
                .max_w(px(width - 16.0))
                // Not `truncate`: GPUI keeps a no-wrap text's first measure, so it would never cut.
                .line_clamp(1)
                .text_ellipsis()
                .child(app.to_owned()),
        );
    pressing(button, true, cx)
}

/// At the right of the buttons: float the player, or, while it floats, put it away.
pub(super) fn pop_out(out: bool, cx: &mut Context<Island>) -> impl IntoElement + use<> {
    let glyph = if out { rgb(GLYPH) } else { rgba(DIM) };
    let button = div()
        .id("media-float")
        .absolute()
        .right_0()
        .top_0()
        .size(px(BUTTON.1))
        .rounded(px(10.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|style| style.bg(rgba(0xffffff14)))
        .child(icons::icon(Icon::Open, 18.0, glyph))
        .on_click(cx.listener(|island, _: &ClickEvent, _window, cx| {
            cx.stop_propagation();
            log("media float button");
            // The player has left the open notch: it folds out of the way.
            island.update_media(cx, |media, _, cx| {
                media.toggle_floating(cx).then_some(Effect::PulledOut)
            });
        }));
    pressing(button, true, cx)
}
