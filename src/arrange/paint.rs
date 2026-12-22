//! The ring's light, a rounded stretch of its band, and the small screen in its middle that shows
//! where the window would go.

use std::f32::consts::{PI, TAU};

use gpui::{
    Background, Div, PathBuilder, Pixels, Point, Rgba, Window, div, linear_color_stop,
    linear_gradient, point, prelude::*, px,
};

/// The ring's radius, and the band the light runs in: its middle and how wide it is. Logical
/// pixels at full size.
pub(super) const RADIUS: f32 = 60.0;
const BAND: f32 = 48.0;
const WIDTH: f32 = 14.0;
/// The small screen in the middle.
const SCREEN: (f32, f32) = (38.0, 25.0);

pub(super) fn faded(rgb: u32, alpha: f32) -> Rgba {
    let part = |shift: u32| (rgb >> shift & 0xff) as f32 / 255.0;
    Rgba {
        r: part(16),
        g: part(8),
        b: part(0),
        a: alpha.clamp(0.0, 1.0),
    }
}

/// `rgb` part of the way to white.
fn lighter(rgb: u32, part: f32) -> u32 {
    [16, 8, 0].iter().fold(0, |mixed, shift| {
        let from = (rgb >> shift & 0xff) as f32;
        mixed | ((from + (255.0 - from) * part).round() as u32) << shift
    })
}

/// The light, in the accent as macOS shades it: lighter at the top.
pub(super) struct Light {
    /// Its middle, radians clockwise from the top, and how much of the ring it takes up.
    pub middle: f32,
    pub spread: f32,
    pub accent: u32,
    pub alpha: f32,
}

/// The band all round, faint, and the light on it, for a ring `scale` times its full size.
pub(super) fn band(centre: Point<Pixels>, scale: f32, light: &Light, window: &mut Window) {
    let (inner, outer) = ((BAND - WIDTH / 2.0) * scale, (BAND + WIDTH / 2.0) * scale);
    if inner < 1.0 {
        return;
    }
    let track = faded(0xffffff, 0.1);
    if let Ok(path) = whole(centre, inner, outer).build() {
        window.paint_path(path, track);
    }
    if light.alpha <= 0.0 {
        return;
    }
    let shade: Background = linear_gradient(
        180.0,
        linear_color_stop(faded(lighter(light.accent, 0.3), light.alpha), 0.0),
        linear_color_stop(faded(light.accent, light.alpha), 1.0),
    );
    // The round ends reach past the stretch between their middles.
    let cap = (WIDTH / 2.0) / BAND;
    let half = light.spread / 2.0 - cap;
    let path = if light.spread >= TAU - 0.02 {
        whole(centre, inner, outer)
    } else {
        stretch(centre, (inner, outer), light.middle, half.max(0.01))
    };
    if let Ok(path) = path.build() {
        window.paint_path(path, shade);
    }
}

fn whole(centre: Point<Pixels>, inner: f32, outer: f32) -> PathBuilder {
    let mut path = PathBuilder::fill();
    for radius in [outer, inner] {
        let radii = point(px(radius), px(radius));
        path.move_to(along(centre, radius, 0.0));
        path.arc_to(radii, px(0.0), false, true, along(centre, radius, PI));
        path.arc_to(radii, px(0.0), false, true, along(centre, radius, 0.0));
        path.close();
    }
    path
}

fn stretch(
    centre: Point<Pixels>,
    (inner, outer): (f32, f32),
    middle: f32,
    half: f32,
) -> PathBuilder {
    let (from, to) = (middle - half, middle + half);
    let large = 2.0 * half > PI;
    let radii = |radius: f32| point(px(radius), px(radius));
    let end = radii((outer - inner) / 2.0);
    let mut path = PathBuilder::fill();
    path.move_to(along(centre, outer, from));
    path.arc_to(radii(outer), px(0.0), large, true, along(centre, outer, to));
    path.arc_to(end, px(0.0), false, true, along(centre, inner, to));
    path.arc_to(
        radii(inner),
        px(0.0),
        large,
        false,
        along(centre, inner, from),
    );
    path.arc_to(end, px(0.0), false, true, along(centre, outer, from));
    path.close();
    path
}

fn along(from: Point<Pixels>, distance: f32, angle: f32) -> Point<Pixels> {
    point(
        from.x + px(distance * angle.sin()),
        from.y - px(distance * angle.cos()),
    )
}

/// A small screen with the part between `sides` (left, top, right, bottom, 0 to 1) filled.
pub(super) fn screen(sides: [f32; 4]) -> Div {
    const EDGE: f32 = 1.5;
    const ROOM: f32 = 2.0;
    let (width, height) = (
        SCREEN.0 - 2.0 * (EDGE + ROOM),
        SCREEN.1 - 2.0 * (EDGE + ROOM),
    );
    let [left, top, right, bottom] = sides.map(|side| side.clamp(0.0, 1.0));
    div()
        .w(px(SCREEN.0))
        .h(px(SCREEN.1))
        .relative()
        .rounded(px(6.0))
        .border(px(EDGE))
        .border_color(faded(0xffffff, 0.55))
        .child(
            div()
                .absolute()
                .left(px(ROOM + left * width))
                .top(px(ROOM + top * height))
                .w(px(((right - left) * width).max(2.0)))
                .h(px(((bottom - top) * height).max(2.0)))
                .rounded(px(3.0))
                .bg(faded(0xffffff, 1.0)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lighter_accent_keeps_its_channels_apart() {
        assert_eq!(lighter(0x0a84ff, 0.0), 0x0a84ff);
        assert_eq!(lighter(0x000000, 1.0), 0xffffff);
        assert_eq!(lighter(0x640000, 0.5), 0xb28080);
    }
}
