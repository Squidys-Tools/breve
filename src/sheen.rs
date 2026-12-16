//! The glass controls share: a translucent face lit from above with a hairline rim, a bright face
//! for what is chosen, and a glass knob. Switches, segments, buttons and sliders in every panel
//! draw with these, so they read as one material on the notch's glass.

use gpui::{BoxShadow, Rgba, Styled, hsla, linear_color_stop, linear_gradient, point, px, rgba};

/// A control at rest: lighter at its top edge, as if lit from above, with a faint rim.
pub(crate) fn face<E: Styled>(element: E) -> E {
    element
        .bg(linear_gradient(
            180.0,
            linear_color_stop(rgba(0xffffff26), 0.0),
            linear_color_stop(rgba(0xffffff0d), 1.0),
        ))
        .border_1()
        .border_color(rgba(0xffffff1f))
}

/// The same face under the pointer: a little brighter.
pub(crate) fn face_hover<E: Styled>(element: E) -> E {
    element.bg(linear_gradient(
        180.0,
        linear_color_stop(rgba(0xffffff38), 0.0),
        linear_color_stop(rgba(0xffffff1a), 1.0),
    ))
}

/// What is chosen or on: a bright frosted face, for dark text.
pub(crate) fn chosen<E: Styled>(element: E) -> E {
    element
        .bg(linear_gradient(
            180.0,
            linear_color_stop(rgba(0xfffffff7), 0.0),
            linear_color_stop(rgba(0xe4e6ecf0), 1.0),
        ))
        .shadow(vec![lift()])
}

/// A knob riding on a track: glass lit from above, lifted off it by a soft shadow. Bright on a
/// dark track, and toward black (`dark` 1) on a bright one.
pub(crate) fn knob<E: Styled>(element: E, dark: f32) -> E {
    let shade = |light: f32, deep: f32| {
        let value = light + (deep - light) * dark.clamp(0.0, 1.0);
        Rgba {
            r: value,
            g: value,
            b: value,
            a: 1.0,
        }
    };
    element
        .bg(linear_gradient(
            180.0,
            linear_color_stop(shade(1.0, 0.24), 0.0),
            linear_color_stop(shade(0.88, 0.0), 1.0),
        ))
        .shadow(vec![lift()])
}

/// How wide a knob of `base` is `at` of the way across its travel (0 to 1): like a drop of
/// liquid, it stretches as it moves and is round again at either end.
pub(crate) fn knob_width(base: f32, at: f32) -> f32 {
    let along = at.clamp(0.0, 1.0);
    base * (1.0 + 2.0 * along * (1.0 - along))
}

fn lift() -> BoxShadow {
    BoxShadow {
        color: hsla(0.0, 0.0, 0.0, 0.35),
        offset: point(px(0.0), px(1.0)),
        blur_radius: px(3.0),
        spread_radius: px(0.0),
        inset: false,
    }
}
