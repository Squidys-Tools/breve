//! What the notch's player and the floating player are both made of: the art, the progress line
//! and the media buttons.

use std::sync::Arc;

use gpui::{
    AnyElement, ClickEvent, Div, FontWeight, Hsla, ObjectFit, RenderImage, Stateful, div, img,
    prelude::*, px, relative, rgb, rgba,
};

use crate::icons::{self, Icon};
use crate::now_playing::session::{self as media, Button};
use crate::{log, look};
use model::media::{Controls, Progress, Repeat, clock};

pub(super) const DIM: u32 = 0xffffff80;
pub(super) const GLYPH: u32 = 0xebebeb;
const TIMES: f32 = 12.0;
const TIME_WIDTH: f32 = 48.0;
const BAR: f32 = 8.0;
/// An empty art's fill.
const WELL: u32 = 0xffffff14;

/// Elapsed, the bar, and what is left, `TIMES` tall. Without a length (a live stream) the bar
/// stays empty and the times blank, so the buttons don't jump.
pub(super) fn timeline(progress: Option<Progress>) -> Div {
    let time = |text: String| {
        div()
            .w(px(TIME_WIDTH))
            .flex_shrink_0()
            .text_size(px(12.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgba(DIM))
            .child(text)
    };
    let (elapsed, left, fraction) = match progress {
        Some(p) => (
            clock(p.elapsed),
            format!("−{}", clock(p.remaining())),
            p.fraction(),
        ),
        None => (String::new(), String::new(), 0.0),
    };
    div()
        .h(px(TIMES))
        .flex()
        .flex_row()
        .items_center()
        .child(time(elapsed))
        .child(
            div()
                .flex_1()
                .h(px(BAR))
                .rounded_full()
                .bg(rgba(0xffffff26))
                .child(
                    div()
                        .h_full()
                        .w(relative(fraction))
                        .rounded_full()
                        .bg(rgba(0xffffff99)),
                ),
        )
        .child(time(left).flex().justify_end())
}

pub(super) fn art(
    art: Option<&Arc<RenderImage>>,
    side: f32,
    radius: f32,
) -> Option<impl IntoElement + use<>> {
    art.map(|art| {
        img(art.clone())
            .size(px(side))
            .flex_shrink_0()
            .rounded(px(radius))
            .object_fit(ObjectFit::Fill)
    })
}

/// The art, or an empty well with nothing playing or no art.
pub(super) fn picture(image: Option<&Arc<RenderImage>>, side: f32, radius: f32) -> AnyElement {
    match art(image, side, radius) {
        Some(art) => art.into_any_element(),
        None => div()
            .size(px(side))
            .flex_shrink_0()
            .rounded(px(radius))
            .bg(rgba(WELL))
            .flex()
            .items_center()
            .justify_center()
            .child(icons::icon(Icon::Headphones, side * 0.42, rgba(DIM)))
            .into_any_element(),
    }
}

/// A media button `size` big, its glyph `glyph_side` square. Pressing it asks the session's app
/// from the media thread; the icon changes when the app reports back. A button the app doesn't
/// take is greyed and does nothing.
pub(super) fn control(
    button: Button,
    glyph: Icon,
    enabled: bool,
    size: (f32, f32),
    glyph_side: f32,
) -> Stateful<Div> {
    pressable(
        button,
        glyph,
        rgb(GLYPH).into(),
        enabled,
        false,
        size,
        glyph_side,
    )
}

/// The media buttons in a row, `size` big: previous, play/pause and next, between shuffle and
/// repeat (`mode_width` wide) when the app takes them. Each with whether it is enabled.
pub(super) fn transport(
    playing: bool,
    controls: Controls,
    size: (f32, f32),
    mode_width: f32,
) -> Vec<(Stateful<Div>, bool)> {
    let media = [
        (Button::Previous, Icon::Previous, controls.previous, 26.0),
        (
            Button::PlayPause,
            play_pause_glyph(playing),
            controls.play_pause,
            30.0,
        ),
        (Button::Next, Icon::Next, controls.next, 26.0),
    ]
    .map(|(button, glyph, enabled, side)| (control(button, glyph, enabled, size, side), enabled));
    let mode = |button, glyph, on: bool| {
        let colour = if on {
            rgb(GLYPH).into()
        } else {
            rgba(DIM).into()
        };
        (
            pressable(button, glyph, colour, true, on, (mode_width, size.1), 20.0),
            true,
        )
    };
    let shuffle = (controls.shuffle).map(|on| mode(Button::Shuffle, Icon::Shuffle, on));
    let repeat = controls.repeat.map(|repeat| match repeat {
        Repeat::Off => mode(Button::Repeat, Icon::Repeat, false),
        Repeat::List => mode(Button::Repeat, Icon::Repeat, true),
        Repeat::Track => mode(Button::Repeat, Icon::RepeatOne, true),
    });
    shuffle.into_iter().chain(media).chain(repeat).collect()
}

/// Whether the row has shuffle or repeat beside the media buttons, so it packs closer.
pub(super) fn has_modes(controls: Controls) -> bool {
    controls.shuffle.is_some() || controls.repeat.is_some()
}

/// A media button, sitting on the glass as the *Glass style* setting has it: a pill under the
/// pointer, and under a mode that is `on` where the style draws one.
fn pressable(
    button: Button,
    glyph: Icon,
    colour: Hsla,
    enabled: bool,
    on: bool,
    size: (f32, f32),
    glyph_side: f32,
) -> Stateful<Div> {
    let style = look::recipe().button;
    let base = div()
        .id(("media", button as usize))
        .w(px(size.0))
        .h(px(size.1))
        .flex_shrink_0()
        .rounded(px(style.radius.min(size.1 / 2.0)))
        .flex()
        .items_center()
        .justify_center()
        .child(icons::icon(glyph, glyph_side, colour));
    if !enabled {
        return base.opacity(0.3);
    }
    let base = match style.on.filter(|_| on) {
        Some(fill) => base
            .bg(rgba(fill))
            .border_1()
            .border_color(rgba(look::recipe().edge)),
        None => base,
    };
    base.cursor_pointer()
        .hover(move |hovered| hovered.bg(rgba(style.hover)))
        .on_click(move |_: &ClickEvent, _window, cx| {
            cx.stop_propagation();
            log(&format!("media press {button:?}"));
            media::press(button);
        })
}

/// Play or pause, as the track is now.
pub(super) fn play_pause_glyph(playing: bool) -> Icon {
    if playing { Icon::Pause } else { Icon::Play }
}
