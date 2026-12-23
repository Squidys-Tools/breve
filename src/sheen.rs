//! The glass controls share: a translucent face lit from above with a hairline rim, a bright face
//! for what is chosen, and a glass knob. Switches, segments, buttons and sliders in every panel
//! draw with these, so they read as one material on the notch's glass. Buttons, and a knob while it
//! is held or moves, are lenses that bend what the window has drawn behind them.

use gpui::{
    BorderStyle, BoxShadow, Corners, Div, Edges, Hsla, InteractiveElement, IntoElement, PaintQuad,
    ParentElement, Rgba, StatefulInteractiveElement, StyleRefinement, Styled, canvas, div, hsla,
    linear_color_stop, linear_gradient, point, px, rgba,
};
use model::glass::Material;

use crate::look;

/// The hue that tells GPUI's renderers in breve's fork that a quad is glass (`MARK` in their glass.rs).
const GLASS_MARK: f32 = -100.0;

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

/// A lens filling its parent, `radius` round at the corners, over a faint `tint`: what the window
/// has drawn so far shows through it, bent at its rim. The *Glass* setting makes it clear or frosted.
pub(crate) fn glass(radius: f32, tint: Rgba) -> impl IntoElement + Styled {
    let frosted = look::material() == Material::Frosted;
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let scale = window.scale_factor();
            window.paint_quad(PaintQuad {
                bounds,
                // A plain rectangle, or GPUI would cut the quad into pieces.
                corner_radii: Corners::default(),
                border_widths: Edges::default(),
                background: Hsla::from(tint).into(),
                border_color: Hsla {
                    h: GLASS_MARK - scale,
                    s: f32::from(u8::from(frosted)),
                    l: radius * scale,
                    a: 1.0,
                },
                border_style: BorderStyle::Solid,
            });
        },
    )
    .absolute()
    .inset_0()
}

/// A button as a lens, in its own rounded shape, over any fill it has. Its content goes on after.
pub(crate) fn glass_face<E: Styled + ParentElement>(element: E) -> E {
    glass_tinted(element, plain_tint())
}

/// A lens over a picture, dark enough to carry a white glyph.
pub(crate) fn glass_dark<E: Styled + ParentElement>(element: E) -> E {
    let tint = match look::material() {
        Material::Clear => 0x00000059,
        Material::Frosted => 0x0000008c,
    };
    glass_tinted(element, rgba(tint))
}

fn glass_tinted<E: Styled + ParentElement>(mut element: E, tint: Rgba) -> E {
    let radius = corner(element.style());
    // The rim is the lens's own; a border's room is kept so a control is as big as with `face`.
    (element.relative().border_1().border_color(rgba(0x00000000)))
        .child(glass(radius, tint).inset(px(-1.0)))
}

/// A lens that shows only under the pointer. `element` has an id, and its shape already.
pub(crate) fn glass_on_hover<E: Styled + ParentElement + InteractiveElement>(mut element: E) -> E {
    let radius = corner(element.style());
    let lens = div().absolute().inset_0().invisible();
    element.relative().group("glass").child(
        lens.group_hover("glass", |lens| lens.visible())
            .child(glass(radius, plain_tint())),
    )
}

/// A glass button under the pointer: its glass brightens.
pub(crate) fn glass_hover(style: StyleRefinement) -> StyleRefinement {
    style.bg(rgba(0xffffff1f))
}

fn plain_tint() -> Rgba {
    match look::material() {
        Material::Clear => rgba(0xffffff14),
        Material::Frosted => rgba(0xffffff33),
    }
}

/// The corner radius a style asks for, in logical pixels at the usual text size.
fn corner(style: &StyleRefinement) -> f32 {
    let radius = style.corner_radii.top_left.unwrap_or_default();
    f32::from(radius.to_pixels(px(16.0)))
}

/// A switch with its knob `at` of the way from off (0) to on (1), and `swell` of the way from
/// solid to a drop of clear glass, bigger than the track: the track whitens and the knob darkens
/// as it goes. A spring's overshoot carries the knob a little past either end.
pub(crate) fn switch(at: f32, swell: f32) -> Div {
    let shade = at.clamp(0.0, 1.0);
    let lit = |alpha: f32| Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: alpha,
    };
    let width = knob_width(12.0, at);
    let centre = 1.0 + (24.0 - width) * at.clamp(-0.15, 1.15) + width / 2.0;
    let (width, height) = (width + 9.0 * swell, 12.0 + 8.0 * swell);
    let part = || {
        div()
            .absolute()
            .top(px(7.0 - height / 2.0))
            .left(px(centre - width / 2.0))
            .w(px(width))
            .h(px(height))
            .rounded_full()
    };
    let track = div()
        .w(px(28.0))
        .h(px(16.0))
        .flex_none()
        .relative()
        .rounded_full()
        .bg(linear_gradient(
            180.0,
            linear_color_stop(lit(0.24 + 0.76 * shade), 0.0),
            linear_color_stop(lit(0.12 + 0.8 * shade), 1.0),
        ))
        .border_1()
        .border_color(lit(0.14 + 0.3 * shade));
    let track = match swell > 0.0 {
        true => track.child(part().child(glass(height / 2.0, smoke(shade)))),
        false => track,
    };
    match swell < 1.0 {
        true => track.child(knob(part(), shade).opacity(1.0 - swell)),
        false => track,
    }
}

/// A round knob `size` across that is glass, and bigger, while `group` around it is held down.
pub(crate) fn held_knob(group: &'static str, size: f32) -> Div {
    let swelled = size * 1.3;
    // GPUI gives an element no hitbox for `group_active` alone, and then never sets it off: each
    // part's own group gives it one.
    let past = (size - swelled) / 2.0;
    let lens = div()
        .id("knob-lens")
        .group("knob-lens")
        .absolute()
        .inset(px(past))
        .opacity(0.0)
        .group_active(group, |lens| lens.opacity(1.0))
        .child(glass(swelled / 2.0, smoke(0.0)));
    let solid = knob(div().id("knob").group("knob"), 0.0)
        .size_full()
        .rounded_full()
        .group_active(group, |solid| solid.opacity(0.0));
    div().relative().size_full().child(lens).child(solid)
}

/// A swelled knob's tint: a little white on a dark track, and smoke on a bright one.
fn smoke(dark: f32) -> Rgba {
    let light = 1.0 - dark;
    Rgba {
        r: light,
        g: light,
        b: light,
        a: match look::material() {
            Material::Clear => 0.10,
            Material::Frosted => 0.26,
        },
    }
}

/// How wide a knob of `base` is `at` of the way across its travel (0 to 1): like a drop of
/// liquid, it stretches as it moves and is round again at either end.
fn knob_width(base: f32, at: f32) -> f32 {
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
