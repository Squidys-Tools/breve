//! A kit's line in the peek: what it has to say at a glance, such as a paused timer or the
//! line being sung. The first kit in the lineup with something to say has the peek, after the
//! HUD and the Glance and before what plays.

use gpui::{Div, div, prelude::*, px, rgb, rgba};

use crate::frame::PEEK;
use crate::icons::{self, Icon};

const DIM: u32 = 0xffffff99;

pub(crate) struct PeekLine {
    pub(crate) icon: Icon,
    pub(crate) color: u32,
    pub(crate) text: String,
    /// Dim, after the text: a time left.
    pub(crate) detail: Option<String>,
}

impl PeekLine {
    /// Its line, with the ledge's count at the end when anything is on it.
    pub(crate) fn render(self, ledge: usize) -> Div {
        div()
            .w(px(PEEK.0))
            .flex_shrink_0()
            .px(px(14.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .text_xs()
            .child(icons::icon(self.icon, 14.0, rgb(self.color)).flex_shrink_0())
            .child(div().flex_1().min_w(px(0.0)).truncate().child(self.text))
            .children(
                self.detail
                    .map(|detail| div().text_color(rgba(DIM)).child(detail)),
            )
            .children((ledge > 0).then(|| div().text_color(rgba(DIM)).child(ledge.to_string())))
    }
}
