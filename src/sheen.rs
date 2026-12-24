//! The look controls share: a faint face for what holds them, a bright one for what is chosen,
//! flat buttons, and the knobs of switches and sliders, which are lenses while they are held.

use gpui::{
    BoxShadow, Div, Glass, ParentElement, Rgba, StatefulInteractiveElement, Styled, div, hsla,
    linear_color_stop, linear_gradient, point, px, rgb, rgba,
};
use model::glass::Material;
use model::knob::Drawn;
use model::spring::Spring;

use crate::look;

/// How much a sliding highlight trails, for each logical pixel a second, and the most.
const TRAIL: f32 = 0.014;
const MOST_TRAIL: f32 = 14.0;

/// The faint white of a lens.
pub(crate) const LENS: u32 = 0xffffff14;

/// What holds a choice, or is chosen among plain text: a faint even fill.
pub(crate) fn face<E: Styled>(element: E) -> E {
    element
        .bg(rgba(0xffffff1a))
        .border_1()
        .border_color(rgba(0x00000000))
}

/// What is chosen or on: a bright frosted face, for dark text.
pub(crate) fn chosen<E: Styled>(element: E) -> E {
    element
        .bg(linear_gradient(
            180.0,
            linear_color_stop(rgba(0xfffffff7), 0.0),
            linear_color_stop(rgba(0xe4e6ecf0), 1.0),
        ))
        .shadow(vec![lift(0.35)])
}

/// How much of a lens shows, `melted` from solid (0) to glass (1): it is there early, under the
/// solid face that still clears.
pub(crate) fn fade_in(melted: f32) -> f32 {
    (melted * 4.0).min(1.0)
}

/// The highlight of a list's chosen row while it slides there as `cursor` does, `height` tall: how
/// far down it is and how tall, stretched back the way it came.
pub(crate) fn trailing(cursor: &Spring, height: f32) -> (f32, f32) {
    let trail = (cursor.velocity * TRAIL).clamp(-MOST_TRAIL, MOST_TRAIL);
    (cursor.value - trail.max(0.0), height + trail.abs())
}

/// The clear glass of a list's chosen row: it bends the rows it slides over at its rim, and only
/// lights its edge at rest.
pub(crate) fn row_lens(corner_radius: f32) -> Glass {
    Glass::default().corner_radius(px(corner_radius))
}

/// A button: an even, faint fill with no edge, as macOS's are on a dark panel. Glass is for what
/// is held and moves.
pub(crate) fn button<E: Styled + StatefulInteractiveElement>(element: E) -> E {
    unlit(element)
        .hover(|button| button.bg(rgba(0xffffff33)))
        .active(|button| button.bg(rgba(0xffffff47)))
}

/// A button that can't be pressed now.
pub(crate) fn unlit<E: Styled>(element: E) -> E {
    element.bg(rgba(0xffffff21))
}

/// A switch's track and its solid knob, in logical pixels, and how far the knob travels.
const SWITCH: (f32, f32) = (38.0, 18.0);
pub(crate) const SWITCH_KNOB: (f32, f32) = (22.0, 14.0);
pub(crate) const SWITCH_TRAVEL: f32 = SWITCH.0 - SWITCH_KNOB.0 - 2.0 * SWITCH_INSET;
/// A held knob covers its track, whose edges show in it all the same.
const SWITCH_SQUEEZE: f32 = 0.2;
const SWITCH_INSET: f32 = (SWITCH.1 - SWITCH_KNOB.1) / 2.0;

/// A switch with its knob as `drawn`: the track fills with colour as it goes across.
pub(crate) fn switch(drawn: Drawn) -> Div {
    let on = drawn.at.clamp(0.0, 1.0);
    let mix = |off: f32, lit: f32| off + (lit - off) * on;
    let track = Rgba {
        r: mix(1.0, 0.04),
        g: mix(1.0, 0.52),
        b: 1.0,
        a: mix(0.2, 1.0),
    };
    let centre = SWITCH_INSET + SWITCH_KNOB.0 / 2.0 + SWITCH_TRAVEL * drawn.at;
    div()
        .w(px(SWITCH.0))
        .h(px(SWITCH.1))
        .flex_none()
        .relative()
        .rounded_full()
        .bg(track)
        .child(knob(
            SWITCH_KNOB,
            (centre, SWITCH.1 / 2.0),
            drawn,
            SWITCH_SQUEEZE,
        ))
}

/// A knob `size` at rest, its middle at `centre` of its parent: solid white, melting into a clear
/// lens over what its parent has drawn, with its edges showing `squeeze` more of that.
pub(crate) fn knob(size: (f32, f32), centre: (f32, f32), drawn: Drawn, squeeze: f32) -> Div {
    let (width, height) = (size.0 * drawn.width, size.1 * drawn.height);
    let solid = 1.0 - drawn.glass;
    // It clears as it melts.
    let frost = match look::material() {
        Material::Clear => solid,
        Material::Frosted => 1.0,
    };
    let lens = (drawn.glass > 0.0).then(|| {
        (Glass::default()
            .tint(rgba(LENS))
            .squeeze(squeeze)
            .frost(frost))
        .opacity(fade_in(drawn.glass))
    });
    let face = (solid > 0.0).then(|| {
        div()
            .size_full()
            .rounded_full()
            .bg(linear_gradient(
                180.0,
                linear_color_stop(rgb(0xffffff), 0.0),
                linear_color_stop(rgb(0xe9eaee), 1.0),
            ))
            .opacity(solid)
    });
    div()
        .absolute()
        .left(px(centre.0 - width / 2.0))
        .top(px(centre.1 - height / 2.0))
        .w(px(width))
        .h(px(height))
        .rounded_full()
        .shadow(vec![lift(0.35 * solid)])
        .children(lens)
        .children(face)
}

fn lift(alpha: f32) -> BoxShadow {
    BoxShadow {
        color: hsla(0.0, 0.0, 0.0, alpha),
        offset: point(px(0.0), px(1.0)),
        blur_radius: px(3.0),
        spread_radius: px(0.0),
        inset: false,
    }
}
