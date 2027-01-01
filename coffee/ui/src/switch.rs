//! The page switch hanging under the open notch: which page is up, and a way to each.

use breve_core::{Act, App, Look, layout};
use coffee::*;
use model::pager::Page;

use crate::notch::{NotchView, does};
use crate::style::*;
use crate::{Icon, icon};

const INSET: f32 = 4.0;
const PAGE: f32 = (layout::SWITCH.0 - 2.0 * INSET) / Page::ALL.len() as f32;
const TALL: f32 = layout::SWITCH.1 - 2.0 * INSET;

fn face(page: Page) -> (Icon, &'static str) {
    match page {
        Page::Home => (Icon::Home, "Home"),
        Page::Ledge => (Icon::Tray, "Files"),
        Page::Kits => (Icon::Kits, "Kits"),
        Page::Settings => (Icon::Settings, "Settings"),
    }
}

pub fn switch(app: &App, look: Look) -> Option<Node> {
    if look.strip < 0.5 {
        return None;
    }
    let up = app.notch.page();
    let files = app.ledge.ledge.len();
    let pages = Page::ALL.map(|page| {
        let (glyph, name) = face(page);
        let color = if page == up { INK } else { rgba(0xffffffb3) };
        let count = (page == Page::Ledge && files > 0).then(|| words(files).color(color));
        row()
            .w(PAGE)
            .h(TALL)
            .items_center()
            .justify_center()
            .gap(4)
            .rounded_full()
            .cursor(Cursor::Pointer)
            .label(name)
            .ax_selected(page == up)
            .child(icon(glyph, 16.0, color))
            .child(count)
            .on_click(does(Act::Turn(page)))
    });
    let pill = stack()
        .absolute()
        .center_x()
        .bottom(0)
        .w(layout::SWITCH.0)
        .h(layout::SWITCH.1)
        .rounded_full()
        .backdrop_blur(18)
        .bg(rgba(0x000000b3))
        .border(1, rgba(0xffffff24))
        .child(
            stack()
                .key("page-light")
                .absolute()
                .top(INSET - 1.0)
                .left(INSET - 1.0 + PAGE * up.index() as f32)
                .w(PAGE)
                .h(TALL)
                .rounded_full()
                .bg(rgba(0xffffff2e))
                .transition(MOVE),
        )
        .child(
            row()
                .absolute()
                .top(INSET - 1.0)
                .left(INSET - 1.0)
                .children(pages),
        );
    // It comes out from under the notch, and shows only below it.
    Some(
        stack()
            .absolute()
            .left((layout::STAGE.0 - layout::SWITCH.0) / 2.0)
            .top(look.height - look.lift)
            .w(layout::SWITCH.0)
            .h(look.strip)
            .clip()
            .opacity((look.strip / layout::STRIP * 2.0 - 1.0).clamp(0.0, 1.0))
            .on_hover(|this: &mut NotchView, e, cx| this.over_switch(e.value > 0.0, cx))
            .child(pill),
    )
}
