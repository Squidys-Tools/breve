//! breve in a browser page: the real core and the real views, over a desktop that is only a picture.
//! Nothing here reaches a computer. It is for looking at breve and for filming it.

mod desk;
mod host;

use breve_ui::{Breve, NotchView};
use coffee::*;

coffee::app!(|cx| {
    let breve = cx.new(Breve::new(host::Stand::new()));
    breve.update(cx, |breve, _| host::settle_in(breve));
    let notch = cx.new(NotchView::new(breve));
    let desk = cx.new(desk::Desk::new(breve, notch));
    cx.window(Window::new("breve").size(960, 560), desk);
});
