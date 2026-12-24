//! The look controls share: a faint face for what holds them, a bright one for what is chosen,
//! flat buttons, and the knobs of switches and sliders, which are lenses while they are held.

use gpui::{
    BorderStyle, BoxShadow, Corners, Div, Edges, Hsla, IntoElement, PaintQuad, ParentElement, Rgba,
    StatefulInteractiveElement, Styled, canvas, div, hsla, linear_color_stop, linear_gradient,
    point, px, rgb, rgba,
};
use model::glass::Material;
use model::knob::Drawn;

use crate::look;

/// The hue that tells GPUI's renderers in breve's fork that a quad is glass (`MARK` in their glass.rs).
const GLASS_MARK: f32 = -100.0;
/// How far a glass quad reaches past its glass, in logical pixels (`HALO` in their glass.rs).
pub(crate) const GLASS_HALO: f32 = 10.0;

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

/// A round-ended lens filling its parent, over a faint `tint`: what the window has drawn so far
/// shows through it, bent at its rim, and it casts a shadow. `squeeze` is how much its edges show of
/// what is around it, as a share of half its height. `melted` from solid (0)
/// to glass (1), it fades in; `frost` blurs what shows, from clear (0) to frosted (1).
pub(crate) fn glass(
    squeeze: f32,
    tint: Rgba,
    melted: f32,
    frost: f32,
) -> impl IntoElement + Styled {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let scale = window.scale_factor();
            window.paint_quad(PaintQuad {
                bounds: bounds.dilate(px(GLASS_HALO)),
                // A plain rectangle, or GPUI would cut the quad into pieces.
                corner_radii: Corners::default(),
                border_widths: Edges::default(),
                background: Hsla::from(tint).into(),
                border_color: Hsla {
                    h: GLASS_MARK - scale,
                    s: frost,
                    l: squeeze,
                    a: (melted * 4.0).min(1.0),
                },
                border_style: BorderStyle::Solid,
            });
        },
    )
    .absolute()
    .inset_0()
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
    let lens = (drawn.glass > 0.0).then(|| glass(squeeze, rgba(0xffffff14), drawn.glass, frost));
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
