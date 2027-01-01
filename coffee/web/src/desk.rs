//! The stand-in desktop: a wallpaper, the notch hanging over it, and keys that stand in for the system.

use breve_core::{Event as Heard, layout};
use breve_ui::{Breve, NotchView};
use coffee::*;

use crate::host;

pub struct Desk {
    breve: Entity<Breve>,
    notch: Entity<NotchView>,
    wallpaper: Pixels,
}

impl Desk {
    pub fn new(breve: Entity<Breve>, notch: Entity<NotchView>) -> Self {
        Self {
            breve,
            notch,
            wallpaper: host::wallpaper(),
        }
    }

    fn hear(&mut self, event: Heard, cx: &mut Cx) {
        self.breve.update(cx, |breve, _| breve.hear(event));
    }
}

impl View for Desk {
    fn render(&mut self, cx: &mut Cx) -> Node {
        let width = cx.window_size().w;
        let mut desk = stack()
            .size_full()
            .clip()
            .child(image(&self.wallpaper).absolute().inset(0).w_full().h_full())
            .child(
                stack()
                    .absolute()
                    .top(0)
                    .left((width - layout::STAGE.0) / 2.0)
                    .passthrough()
                    .child(view(&self.notch)),
            );
        for (key, event) in host::keys() {
            desk = desk.on_key(key, move |this: &mut Desk, _, cx| {
                for event in event() {
                    this.hear(event, cx);
                }
            });
        }
        desk
    }
}
