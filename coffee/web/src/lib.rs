//! breve in a browser page: the real core and the real views, over a desktop that is only a picture.
//! Nothing here reaches a computer. It is for looking at breve and for filming it.

mod desk;

use breve_stand::{Stand, settle_in};
use breve_ui::{
    Breve, ClipboardView, LauncherView, NotchView, PlayerView, StashView, TransformView,
};
use coffee::*;

coffee::app!(|cx| {
    let breve = cx.new(Breve::new(Stand::new()));
    breve.update(cx, |breve, _| settle_in(breve));
    let surfaces = desk::Surfaces {
        notch: cx.new(NotchView::new(breve)),
        launcher: cx.new(LauncherView::new(breve)),
        clipboard: cx.new(ClipboardView::new(breve)),
        transform: cx.new(TransformView::new(breve)),
        stash: cx.new(StashView::new(breve)),
        player: cx.new(PlayerView::new(breve)),
    };
    let desk = cx.new(desk::Desk::new(breve, surfaces));
    cx.window(Window::new("breve").size(960, 560), desk);
});
