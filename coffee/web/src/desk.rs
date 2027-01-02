//! The stand-in desktop: a wallpaper, the notch hanging over it, and keys that stand in for the system.

use breve_core::clipboard::Act as Clip;
use breve_core::launcher::Act as Launch;
use breve_core::ledge::Act as Ledge;
use breve_core::{Act, Event as Heard, floating, layout, stash};
use breve_stand::{keys, wallpaper};
use breve_ui::{
    Breve, ClipboardView, LauncherView, NotchView, PlayerView, StashView, TransformView, clipboard,
    launcher, transform_keys,
};
use coffee::*;
use model::rise::SIDE;

/// How far what stands in the corner is from it.
const MARGIN: f32 = 16.0;

/// Each of breve's, as it is drawn.
pub struct Surfaces {
    pub notch: Entity<NotchView>,
    pub launcher: Entity<LauncherView>,
    pub clipboard: Entity<ClipboardView>,
    pub transform: Entity<TransformView>,
    pub stash: Entity<StashView>,
    pub player: Entity<PlayerView>,
}

pub struct Desk {
    breve: Entity<Breve>,
    surfaces: Surfaces,
    wallpaper: Pixels,
}

impl Desk {
    pub fn new(breve: Entity<Breve>, surfaces: Surfaces) -> Self {
        Self {
            breve,
            surfaces,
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
            .child(stage(layout::STAGE.0).child(view(&self.surfaces.notch)));
        desk = desk
            .child(stage(launcher::STAGE.0).child(view(&self.surfaces.launcher)))
            .child(stage(clipboard::STAGE.0).child(view(&self.surfaces.clipboard)));
        let app = &self.breve.read(cx).app;
        let float = |at: (f32, f32), size: (f32, f32)| {
            stack()
                .absolute()
                .left(width / 2.0 + at.0 - size.0 / 2.0)
                .top(at.1 - size.1 / 2.0)
                .passthrough()
        };
        desk = desk
            .child(float(app.stash.float.at, stash::STAGE).child(view(&self.surfaces.stash)))
            .child(
                float(app.floating.float.at, floating::STAGE).child(view(&self.surfaces.player)),
            );
        let moved = app.transform.dragged;
        desk = desk.child(
            stack()
                .absolute()
                .right(MARGIN - SIDE - moved.0)
                .bottom(MARGIN - moved.1)
                .passthrough()
                .child(view(&self.surfaces.transform)),
        );
        let toggles = [
            ("l", Act::Launcher(Launch::Toggle)),
            ("y", Act::Clipboard(Clip::Toggle)),
            ("t", Act::Ledge(Ledge::Transform)),
            ("s", Act::Stash(stash::Act::Toggle)),
            ("q", Act::Floating(floating::Act::Toggle)),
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
