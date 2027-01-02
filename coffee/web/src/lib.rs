//! breve in a browser page: the real core and the real views, over a desktop that is only a picture.
//! Nothing here reaches a computer. It is for looking at breve and for filming it.

mod desk;

use breve_stand::{Stand, settle_in};
use breve_ui::{Breve, ClipboardView, LauncherView, NotchView, TransformView};
use coffee::*;

coffee::app!(|cx| {
    let breve = cx.new(Breve::new(Stand::new()));
    breve.update(cx, |breve, _| settle_in(breve));
    let notch = cx.new(NotchView::new(breve));
    let launcher = cx.new(LauncherView::new(breve));
    let clipboard = cx.new(ClipboardView::new(breve));
    let transform = cx.new(TransformView::new(breve));
    let desk = cx.new(desk::Desk::new(
        breve, notch, launcher, clipboard, transform,
    ));
    cx.window(Window::new("breve").size(960, 560), desk);
});
