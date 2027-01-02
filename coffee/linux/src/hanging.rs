//! Coffee's one canvas, and breve on it: what hangs from the screen's top edge, and beside it what stands in its corner.
//! Which window shows which part is `pane`'s.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use breve_core::{
    Act, App, Ask, Event, Keys, clipboard, floating, launcher, layout, ledge, stash, transform,
};
use breve_stand::{Stand, keys, settle_in};
use breve_ui::{
    Breve, ClipboardView, Host, LauncherView, NotchView, PlayerView, StashView, TransformView,
    reach, reach_in_corner, reach_in_player, reach_in_stash, transform_keys,
};
use coffee::*;
use model::open_cause::OpenCause;

use crate::pane::{Place, Wish};

thread_local! {
    static BREVE: Cell<Option<Entity<Breve>>> = const { Cell::new(None) };
}

/// The part for what hangs, large enough for the largest of it.
pub const TOP: (f32, f32) = (
    largest([
        layout::STAGE.0,
        breve_ui::launcher::STAGE.0,
        breve_ui::clipboard::STAGE.0,
    ]),
    largest([
        layout::STAGE.1,
        breve_ui::launcher::STAGE.1,
        breve_ui::clipboard::STAGE.1,
    ]),
);

/// The whole canvas.
pub const SIZE: (f32, f32) = {
    let last = Place::Player.part();
    let tallest = largest([TOP.1, transform::STAGE.1, stash::STAGE.1]);
    (last.x + last.w, largest([tallest, last.h, 0.0]))
};

const fn largest([a, b, c]: [f32; 3]) -> f32 {
    a.max(b).max(c)
}

/// What breve can be called up with from outside, by name.
fn called(words: &str) -> Option<Act> {
    match words {
        "launcher" => Some(Act::Launcher(launcher::Act::Toggle)),
        "clipboard" => Some(Act::Clipboard(clipboard::Act::Toggle)),
        "transform" => Some(Act::Ledge(ledge::Act::Transform)),
        "stash" => Some(Act::Stash(stash::Act::Toggle)),
        "player" => Some(Act::Floating(floating::Act::Toggle)),
        "notch" => Some(Act::Open(OpenCause::Opened)),
        _ => None,
    }
}

/// Someone called breve up from outside. What only the stand-in system can say goes by the key a page has for it.
pub fn call(words: String) {
    coffee::on_main(move |cx| {
        let Some(breve) = BREVE.get() else {
            return;
        };
        if let Some(act) = called(&words) {
            breve.update(cx, |breve, _| breve.act(act));
        } else if let Some((_, said)) = keys().into_iter().find(|(key, _)| *key == words) {
            for event in said() {
                breve.update(cx, |breve, _| breve.hear(event));
            }
        } else {
            eprintln!("breve: nothing is called {words:?}");
        }
    });
}

/// What the windows have to follow.
#[derive(Clone, Default)]
pub struct Wishes {
    /// What of breve there is now, which is a window each. What hangs is always there.
    pub panes: Rc<RefCell<Vec<(Place, Wish)>>>,
    pub keys: Rc<Cell<Keys>>,
}

/// The stand-in system, but for who has the keyboard, which is the windows' to say.
struct Linux {
    stand: Stand,
    keys: Rc<Cell<Keys>>,
}

impl Host for Linux {
    fn ask(&mut self, ask: Ask, answers: &mut Vec<Event>) {
        match ask {
            Ask::Keys(keys) => self.keys.set(keys),
            ask => self.stand.ask(ask, answers),
        }
    }

    fn due(&mut self, now: Instant, answers: &mut Vec<Event>) -> Option<Instant> {
        self.stand.due(now, answers)
    }
}

fn wishes(app: &App) -> Vec<(Place, Wish)> {
    let (transform, stash, player) = (&app.transform, &app.stash, &app.floating.float);
    let all = [
        (
            true,
            Place::Top,
            Wish {
                held: reach(app, TOP.0 / 2.0),
                ..Wish::default()
            },
        ),
        (
            transform.is_seen(),
            Place::Corner,
            Wish {
                held: reach_in_corner(app),
                at: transform.dragged,
                typed: transform.look().is_some(),
            },
        ),
        (
            stash.float.is_seen(),
            Place::Stash,
            Wish {
                held: reach_in_stash(app),
                at: stash.float.at,
                typed: stash.rename.is_some(),
            },
        ),
        (
            player.is_seen(),
            Place::Player,
            Wish {
                held: reach_in_player(app),
                at: player.at,
                typed: false,
            },
        ),
    ];
    (all.into_iter())
        .filter(|(is_seen, ..)| *is_seen)
        .map(|(_, place, wish)| (place, wish))
        .collect()
}

struct Hanging {
    breve: Entity<Breve>,
    notch: Entity<NotchView>,
    launcher: Entity<LauncherView>,
    clipboard: Entity<ClipboardView>,
    transform: Entity<TransformView>,
    stash: Entity<StashView>,
    player: Entity<PlayerView>,
    wishes: Wishes,
}

impl View for Hanging {
    fn render(&mut self, cx: &mut Cx) -> Node {
        let app = &self.breve.read(cx).app;
        *self.wishes.panes.borrow_mut() = wishes(app);
        let stage = |wide: f32| {
            stack()
                .absolute()
                .top(0)
                .left((TOP.0 - wide) / 2.0)
                .passthrough()
        };
        // Clipped, so that nothing in one window is drawn in the other.
        let part = |place: Place| {
            let part = place.part();
            stack()
                .absolute()
                .top(part.y)
                .left(part.x)
                .w(part.w)
                .h(part.h)
                .clip()
                .passthrough()
        };
        let root = stack()
            .size_full()
            .passthrough()
            .child(
                part(Place::Top)
                    .child(stage(layout::STAGE.0).child(view(&self.notch)))
                    .child(stage(breve_ui::launcher::STAGE.0).child(view(&self.launcher)))
                    .child(stage(breve_ui::clipboard::STAGE.0).child(view(&self.clipboard))),
            )
            .child(part(Place::Corner).child(view(&self.transform)))
            .child(part(Place::Stash).child(view(&self.stash)))
            .child(part(Place::Player).child(view(&self.player)));
        transform_keys::<Self>(root, self.breve)
    }
}

/// Start Coffee with breve in it. It returns at once, and goes on by what it asked for meanwhile.
pub fn hang(wishes: Wishes) {
    coffee::run(move |cx| {
        let breve = cx.new(Breve::new(Linux {
            stand: Stand::new(),
            keys: Rc::clone(&wishes.keys),
        }));
        breve.update(cx, |breve, _| settle_in(breve));
        BREVE.set(Some(breve));
        let hanging = Hanging {
            notch: cx.new(NotchView::new(breve)),
            launcher: cx.new(LauncherView::new(breve)),
            clipboard: cx.new(ClipboardView::new(breve)),
            transform: cx.new(TransformView::new(breve)),
            stash: cx.new(StashView::new(breve)),
            player: cx.new(PlayerView::new(breve)),
            breve,
            wishes,
        };
        let hanging = cx.new(hanging);
        cx.window(Window::new("breve").size(SIZE.0, SIZE.1), hanging);
    });
}
