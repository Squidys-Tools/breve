//! What stands in the screen's corner: a body of the notch's glass, round at every corner, with the same light along its
//! bottom.

use breve_core::App;
use breve_core::settings::Setting;
use breve_core::transform::Look;
use coffee::*;
use model::notch::{MAX_RADIUS, SETTLE};
use model::rise::Body;

use crate::hung::{RIM, black_until, glazed};

fn radius(body: Body) -> f32 {
    MAX_RADIUS.min(body.height / 2.0)
}

/// The body, as a place on its stage.
pub fn place(body: Body) -> Rect {
    Rect {
        x: body.left,
        y: body.top,
        w: body.width,
        h: body.height,
    }
}

/// `content`, `tall`, in the middle of a body that springs about its own, so that it is uncovered and not squashed.
pub fn middle(look: Look, tall: f32, content: Node) -> Node {
    let top = (look.body.height - tall) / 2.0;
    stack().child(content.absolute().left(0).top(top))
}

/// The body with `content` in it, laid out `full` wide whatever the body's width is as it comes up, and `shown` so far.
pub fn slab(app: &App, body: Body, reach: f32, full: f32, shown: f32, content: Node) -> Node {
    let page = content
        .absolute()
        .top(SETTLE * (1.0 - shown))
        .left((body.width - full) / 2.0)
        .w(full)
        .opacity(shown);
    let lit = !app.settings.is_on(Setting::Black);
    let glass = stack()
        .absolute()
        .left(body.left)
        .top(body.top)
        .w(body.width)
        .h(body.height)
        .rounded(radius(body))
        .clip()
        .opaque();
    glazed(glass, app, body.height, reach)
        .child(page)
        .child(lit.then(|| rim(body, reach)))
}

/// The light fades out up the sides to where the body is black.
fn rim(body: Body, reach: f32) -> Node {
    let round = radius(body);
    let tall = (body.height - black_until(reach))
        .max(round)
        .min(body.height);
    stack()
        .absolute()
        .left(0)
        .bottom(0)
        .w(body.width)
        .h(tall)
        .passthrough()
        .clip()
        .fade_edges(tall, 0, 0, 0)
        .child(
            stack()
                .absolute()
                .bottom(0)
                .w(body.width)
                .h(body.height)
                .rounded(round)
                .border_l(1, RIM)
                .border_r(1, RIM)
                .border_b(1, RIM),
        )
}
