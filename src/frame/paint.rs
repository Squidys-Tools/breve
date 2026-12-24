//! Painting a frame: the glass fill, the ears and rim, and the page capsule under the notch.

use gpui::{
    AnyElement, Background, Div, ExternalPaths, Pixels, Point, Size, Window, canvas, div,
    linear_color_stop, linear_gradient, point, prelude::*, px, rgb, rgba,
};

use crate::{look, os};

use super::{
    BLACK_UNTIL, CAPSULE, CAPSULE_EDGE, CAPSULE_FILL, DWM_RADIUS, FLOATING_LENS_FLOOR, Frame,
    Glass, Hang, LENS_CLEAR_AT, LENS_FLOOR, LENS_TOP, PEEK, RIM, STASH_FLOOR,
};

/// Whether the pointer is over the window. A Wayland one that shrinks from under a still pointer
/// isn't told that it left, so where the pointer was last counts too.
fn is_hovered(window: &Window) -> bool {
    window.is_window_hovered() && window.mouse_position().y < window.viewport_size().height
}

impl Frame {
    /// The page capsule holding `capsule`, the body holding `content`, then the ears and rim
    /// drawn over it, for a window of `viewport`'s size on its way to a body `target_height` tall.
    /// Sliding out, all of it is drawn that far above the window's top, which cuts it off.
    pub fn draw(
        &self,
        viewport: Size<Pixels>,
        target_height: f32,
        content: AnyElement,
        capsule: Option<AnyElement>,
    ) -> [AnyElement; 3] {
        // Folded away the window keeps a pixel, which a Win32 region hides; a Wayland surface
        // shows whatever is drawn in it. There that row is the top edge, as nothing else can see.
        if self.applied.is_some_and(|(_, _, hidden, _, _)| hidden) {
            let hwnd = self.hwnd;
            if let Some(hwnd) = hwnd {
                os::note_hover(hwnd, false);
            }
            let edge = canvas(
                |_, _, _| {},
                move |_, (), window, cx| {
                    if let Some(hwnd) = hwnd {
                        let pressed = cx.has_active_drag();
                        os::note_edge(hwnd, is_hovered(window) || pressed, pressed);
                    }
                },
            )
            .size_full();
            return [
                edge.into_any_element(),
                div().into_any_element(),
                div().into_any_element(),
            ];
        }
        let (notch, Hang { strip, lift }) = self.outline(viewport);
        let look = self.look();
        let black = rgba(0x000000ff);
        let body = |fill: Background| -> Div {
            div()
                .absolute()
                .top(px(-lift))
                .bg(fill)
                .overflow_hidden()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .drag_over::<ExternalPaths>(|style, _, _, _| style.bg(rgb(0x14213d)))
                .child(content)
        };

        // Black at the top, giving way to glass near the bottom: Droppy's dynamic glass, on the
        // stash as on the notch. The closed notch is black all the way down, like the
        // real one. The band is measured on the height the body is growing to, so the glass
        // rises out of the black as it opens rather than the black sliding down with it.
        let h = notch.height.max(1.0);
        let reach = target_height.max(h);
        let black_px = (reach * BLACK_UNTIL).max(PEEK.1).min(reach);
        let black_until = (black_px / h).min(1.0);
        let glass_share = if reach > black_px {
            ((h - black_px) / (reach - black_px)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let shade = self.shade();
        let edge_fill = |floor: u32| {
            let alpha = 255.0 - glass_share * (255.0 - (floor & 0xff) as f32);
            let bottom = (floor & 0xffffff00) | alpha.round() as u32;
            linear_gradient(
                180.0,
                linear_color_stop(black, black_until),
                linear_color_stop(rgba(bottom), 1.0),
            )
        };
        // Over a lens the glass is the whole body's, and only the top is dark. It clears as the body
        // grows, from the black of the peek.
        let floor = match shade {
            Shade::Lens(floor) => floor,
            Shade::Even(_) | Shade::Edge(_) => 0x000000ff,
        };
        let grown = ((h - PEEK.1) / (reach - PEEK.1).max(1.0)).clamp(0.0, 1.0);
        let lens_fill = move |y: f32| {
            let down = (y / (LENS_CLEAR_AT * reach)).min(1.0);
            let alpha = |fill: u32| (fill & 0xff) as f32;
            let clear = alpha(LENS_TOP) + (alpha(floor) - alpha(LENS_TOP)) * down;
            rgba((255.0 - grown * (255.0 - clear)).round() as u32)
        };
        let ear_fill: Background = match shade {
            Shade::Even(_) | Shade::Edge(_) => black.into(),
            Shade::Lens(_) => linear_gradient(
                180.0,
                linear_color_stop(lens_fill(0.0), 0.0),
                linear_color_stop(lens_fill(notch.ear), 1.0),
            ),
        };
        let fill = match shade {
            Shade::Even(fill) => fill,
            Shade::Edge(floor) => edge_fill(floor),
            Shade::Lens(_) => {
                let (top, clear_at) = (lens_fill(0.0), LENS_CLEAR_AT * reach);
                linear_gradient(
                    180.0,
                    linear_color_stop(top, 0.0),
                    linear_color_stop(lens_fill(clear_at), (clear_at / h).min(1.0)),
                )
            }
        };
        let (body, radius) = if self.is_floating() {
            let radius = self.float_radius(h);
            (body(fill).left_0().size_full().rounded(px(radius)), radius)
        } else {
            let radius = if look.has_ears() {
                notch.radius
            } else {
                DWM_RADIUS
            };
            let body = body(fill)
                .left(px(notch.ear_slot))
                .w(px(notch.body_width))
                .h(px(notch.height))
                .rounded_bl(px(radius))
                .rounded_br(px(radius));
            (body, radius)
        };

        // The ears, black like the edge they join, and the rim along the bottom. The ears are
        // softer than a circle, as Droppy's are: a cubic with its handles halfway in.
        let ear = notch.ear;
        let slot = notch.ear_slot;
        let rim_from = black_px.min(h);
        // The lens lights its own edge.
        let rim = look != Glass::Solid && !self.lensed && notch.height >= PEEK.1;
        let hwnd = self.hwnd;
        let shapes = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                // A hover change repaints the window, so this is always current.
                if let Some(hwnd) = hwnd {
                    os::note_hover(hwnd, is_hovered(window));
                }
                let o = bounds.origin;
                let width: f32 = bounds.size.width.into();
                let p = |x: f32, y: f32| point(o.x + px(x), o.y + px(y));
                if ear >= 0.5 {
                    for (edge, out) in [(slot, -1.0f32), (width - slot, 1.0)] {
                        let mut path = gpui::PathBuilder::fill();
                        path.move_to(p(edge + out * ear, 0.0));
                        path.line_to(p(edge, 0.0));
                        path.line_to(p(edge, ear));
                        path.cubic_bezier_to(
                            p(edge + out * ear, 0.0),
                            p(edge, ear * 0.5),
                            p(edge + out * ear * 0.5, 0.0),
                        );
                        if let Ok(path) = path.build() {
                            window.paint_path(path, ear_fill);
                        }
                    }
                }
                if rim {
                    paint_rim(window, o, (slot, width - slot), (rim_from, h), radius);
                }
            },
        )
        .absolute()
        .top(px(-lift))
        .left_0()
        .w_full()
        .h(px(notch.height));

        // The capsule slides out from under the notch, so it shows only below it.
        let capsule_fill = match look {
            Glass::Blur | Glass::HostBlur | Glass::Tint => rgba(self.tint(CAPSULE_FILL)),
            Glass::Solid => black,
            Glass::Acrylic | Glass::Clear => rgba(0x00000000),
        };
        let capsule = capsule.filter(|_| strip >= 0.5).map(|inner| {
            div()
                .absolute()
                .top(px(notch.height - lift))
                .left_0()
                .w_full()
                .h(px(strip))
                .overflow_hidden()
                .flex()
                .flex_col()
                .justify_end()
                .items_center()
                .child(
                    div()
                        .w(px(CAPSULE.0))
                        .h(px(CAPSULE.1))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(capsule_fill)
                        .border_1()
                        .border_color(rgba(CAPSULE_EDGE))
                        .child(inner),
                )
        });
        [
            capsule.map_or_else(|| div().into_any_element(), IntoElement::into_any_element),
            body.into_any_element(),
            shapes.into_any_element(),
        ]
    }

    /// A floating body's fill as [`Frame::draw`] paints it, for a window that paints its body
    /// itself (the window switcher, around DWM's thumbnails), for a body `height` tall.
    pub fn body_fill(&self, height: f32) -> Background {
        match self.shade() {
            Shade::Even(fill) => fill,
            Shade::Lens(floor) => rgba(floor).into(),
            Shade::Edge(floor) => {
                let knee = (height * BLACK_UNTIL).max(PEEK.1).min(height);
                linear_gradient(
                    180.0,
                    linear_color_stop(rgba(0x000000ff), (knee / height.max(1.0)).min(1.0)),
                    linear_color_stop(rgba(floor), 1.0),
                )
            }
        }
    }

    /// The edge round an evenly glazed floating body `height` tall.
    pub fn rim(&self, height: f32) -> Option<AnyElement> {
        if self.look() == Glass::Solid {
            return None;
        }
        let edge = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .rounded(px(self.float_radius(height)))
            .border_1()
            .border_color(rgba(CAPSULE_EDGE));
        Some(edge.into_any_element())
    }

    /// `fill` in the *Glass* setting's material, dark enough to read over with no glass behind it.
    fn tint(&self, fill: u32) -> u32 {
        let fill = look::material().tint(fill);
        if self.bare {
            fill.max(STASH_FLOOR)
        } else {
            fill
        }
    }

    /// The body's fill, in the *Glass* setting's material.
    fn shade(&self) -> Shade {
        let tint = |floor: u32| self.tint(floor);
        match self.look() {
            Glass::Blur | Glass::HostBlur | Glass::Tint if self.even => {
                Shade::Even(rgba(tint(self.floor)).into())
            }
            Glass::Blur | Glass::HostBlur if self.lensed && self.is_floating() => {
                Shade::Even(rgba(tint(FLOATING_LENS_FLOOR)).into())
            }
            Glass::Blur | Glass::HostBlur if self.lensed => Shade::Lens(tint(LENS_FLOOR)),
            Glass::Blur | Glass::HostBlur | Glass::Tint => Shade::Edge(tint(self.floor)),
            Glass::Acrylic => Shade::Edge(tint(0x00000000)),
            Glass::Solid => Shade::Even(rgba(0x000000ff).into()),
            Glass::Clear => Shade::Even(rgba(0x00000000).into()),
        }
    }
}

/// How a body is filled: evenly, black at the top giving way to glass of this floor, or a lens's
/// glass to nearly the top.
#[derive(Clone, Copy)]
enum Shade {
    Even(Background),
    Edge(u32),
    Lens(u32),
}

/// The rim along a body's sides from `rows.0` and round its bottom at `rows.1`, between `across`.
fn paint_rim(
    window: &mut Window,
    origin: Point<Pixels>,
    across: (f32, f32),
    rows: (f32, f32),
    radius: f32,
) {
    let p = |x: f32, y: f32| point(origin.x + px(x), origin.y + px(y));
    // The stroke is centred on the path: half a pixel in keeps it whole.
    let (l, r, b) = (across.0 + 0.5, across.1 - 0.5, rows.1 - 0.5);
    let from = rows.0;
    let c = radius.min((b - from).max(0.0));
    let k = 0.45;
    let mut path = gpui::PathBuilder::stroke(px(1.0));
    path.move_to(p(l, from));
    path.line_to(p(l, b - c));
    path.cubic_bezier_to(p(l + c, b), p(l, b - c * k), p(l + c * k, b));
    path.line_to(p(r - c, b));
    path.cubic_bezier_to(p(r, b - c), p(r - c * k, b), p(r, b - c * k));
    path.line_to(p(r, from));
    if let Ok(path) = path.build() {
        let glow = linear_gradient(
            180.0,
            linear_color_stop(rgba(RIM & 0xffffff00), 0.0),
            linear_color_stop(rgba(RIM), 1.0),
        );
        window.paint_path(path, glow);
    }
}
