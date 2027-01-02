//! Home: what is playing, where it is, and its buttons.

use breve_core::floating::Act as Float;
use breve_core::{Act, App, layout};
use coffee::*;

use crate::notch::{NotchView, does};
use crate::playing::{bars, buttons, picture, timeline, titles};
use crate::style::*;
use crate::{Icon, icon};

const PAD: f32 = 16.0;
const TOP: f32 = 14.0;
const ART: f32 = 48.0;

pub fn home(app: &App, art: Option<&Pixels>) -> Node {
    let card = app.player.playing.card();
    let art = picture(art.filter(|_| card.is_some()), ART, 10.0)
        .key("art")
        .cursor(Cursor::Grab)
        .on_drag(|this: &mut NotchView, e, cx| {
            if e.phase == Phase::Ended {
                this.act(Act::Floating(Float::LetGo), cx);
            } else if this.pulled || this.pull.is_far(e) {
                this.pulled = true;
                // From the middle of the screen's top edge, where the notch hangs.
                let at = (PAD + e.pos.x - layout::OPEN.0 / 2.0, TOP + e.pos.y);
                this.act(Act::Floating(Float::PullOut(at.0, at.1)), cx);
            }
            this.pulled &= e.phase != Phase::Ended;
        });
    let header = row()
        .h(ART)
        .items_center()
        .gap(12)
        .child(art)
        .child(titles(app, TITLE, 13.0, "Play something and it shows here"))
        .child(bars(app, 22.0, 4.0));
    let out = app.floating.float.is_open();
    let float = button(icon(Icon::Open, 16.0, if out { INK } else { DIM }))
        .absolute()
        .right(0)
        .top(8)
        .w(28)
        .h(28)
        .items_center()
        .justify_center()
        .rounded(8)
        .hover(|n| n.bg(FACE))
        .label(if out {
            "Put the player away"
        } else {
            "Float the player"
        })
        .on_click(does(Act::Floating(Float::Toggle)));
    let wide = layout::OPEN.0 - 2.0 * PAD;
    col()
        .size_full()
        .px(PAD)
        .pt(TOP)
        .child(header)
        .child(timeline::<NotchView>(app, "seek", wide).mt(6))
        .child(
            stack()
                .w(wide)
                .mt(4)
                .child(buttons::<NotchView>(app, 48.0).w(wide))
                .child(float),
        )
}
