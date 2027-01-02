//! The stand-in desktop: a wallpaper, the notch hanging over it, and keys that stand in for the system.

use breve_core::clipboard::Act as Clip;
use breve_core::launcher::Act as Launch;
use breve_core::ledge::Act as Ledge;
use breve_core::{Act, Event as Heard, layout};
use breve_stand::{keys, wallpaper};
use breve_ui::{
    Breve, ClipboardView, LauncherView, NotchView, TransformView, clipboard, launcher,
    transform_keys,
};
use coffee::*;
use model::rise::SIDE;

/// How far what stands in the corner is from it.
const MARGIN: f32 = 16.0;

pub struct Desk {
    breve: Entity<Breve>,
    notch: Entity<NotchView>,
    launcher: Entity<LauncherView>,
    clipboard: Entity<ClipboardView>,
    transform: Entity<TransformView>,
    wallpaper: Pixels,
}

impl Desk {
    pub fn new(
        breve: Entity<Breve>,
        notch: Entity<NotchView>,
        launcher: Entity<LauncherView>,
        clipboard: Entity<ClipboardView>,
        transform: Entity<TransformView>,
    ) -> Self {
        Self {
            breve,
            notch,
            launcher,
            clipboard,
            transform,
            wallpaper: wallpaper(),
        }
    }

    fn hear(&mut self, event: Heard, cx: &mut Cx) {
        self.breve.update(cx, |breve, _| breve.hear(event));
    }
}

impl View for Desk {
    fn render(&mut self, cx: &mut Cx) -> Node {
        let width = cx.window_size().w;
        let stage = |wide: f32| {
            stack()
                .absolute()
                .top(0)
                .left((width - wide) / 2.0)
                .passthrough()
        };
        let mut desk = stack()
            .size_full()
            .clip()
            .child(image(&self.wallpaper).absolute().inset(0).w_full().h_full())
            .child(stage(layout::STAGE.0).child(view(&self.notch)));
        desk = desk
            .child(stage(launcher::STAGE.0).child(view(&self.launcher)))
            .child(stage(clipboard::STAGE.0).child(view(&self.clipboard)));
        let moved = self.breve.read(cx).app.transform.dragged;
        desk = desk.child(
            stack()
                .absolute()
                .right(MARGIN - SIDE - moved.0)
                .bottom(MARGIN - moved.1)
                .passthrough()
                .child(view(&self.transform)),
        );
        let toggles = [
            ("l", Act::Launcher(Launch::Toggle)),
            ("y", Act::Clipboard(Clip::Toggle)),
            ("t", Act::Ledge(Ledge::Transform)),
        ];
        for (key, act) in toggles {
            desk = desk.on_key(key, move |this: &mut Desk, _, cx| {
                this.breve.update(cx, |breve, _| breve.act(act.clone()));
            });
        }
        for (key, event) in keys() {
            desk = desk.on_key(key, move |this: &mut Desk, _, cx| {
                for event in event() {
                    this.hear(event, cx);
                }
            });
        }
        transform_keys::<Self>(desk, self.breve)
    }
}
