//! What is in the window: every surface of breve's that hangs from the screen's edge, each on its own stage in the middle.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use breve_core::{Act, Ask, Event, clipboard, launcher, layout};
use breve_stand::{Stand, keys, settle_in};
use breve_ui::{Breve, ClipboardView, Host, LauncherView, NotchView, reach};
use coffee::*;
use model::open_cause::OpenCause;

thread_local! {
    static BREVE: Cell<Option<Entity<Breve>>> = const { Cell::new(None) };
}

/// The window, large enough for the largest of them.
pub const SIZE: (f32, f32) = (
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

const fn largest([a, b, c]: [f32; 3]) -> f32 {
    a.max(b).max(c)
}

/// What breve can be called up with from outside, by name.
fn called(words: &str) -> Option<Act> {
    match words {
        "launcher" => Some(Act::Launcher(launcher::Act::Toggle)),
        "clipboard" => Some(Act::Clipboard(clipboard::Act::Toggle)),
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

/// What the window itself has to follow.
#[derive(Clone, Default)]
pub struct Wishes {
    /// Where presses are breve's.
    pub held: Rc<RefCell<Vec<Rect>>>,
    /// A palette is being typed into.
    pub keys: Rc<Cell<bool>>,
}

/// The stand-in system, but for who has the keyboard, which is the window's to say.
struct Linux {
    stand: Stand,
    keys: Rc<Cell<bool>>,
}

impl Host for Linux {
    fn ask(&mut self, ask: Ask, answers: &mut Vec<Event>) {
        match ask {
            Ask::Keys(wanted) => self.keys.set(wanted),
            ask => self.stand.ask(ask, answers),
        }
    }
}

struct Hanging {
    breve: Entity<Breve>,
    notch: Entity<NotchView>,
    launcher: Entity<LauncherView>,
    clipboard: Entity<ClipboardView>,
    wishes: Wishes,
}

impl View for Hanging {
    fn render(&mut self, cx: &mut Cx) -> Node {
        let held = reach(&self.breve.read(cx).app, SIZE.0 / 2.0);
        *self.wishes.held.borrow_mut() = held;
        let stage = |wide: f32| {
            stack()
                .absolute()
                .top(0)
                .left((SIZE.0 - wide) / 2.0)
                .passthrough()
        };
        stack()
            .size_full()
            .passthrough()
            .child(stage(layout::STAGE.0).child(view(&self.notch)))
            .child(stage(breve_ui::launcher::STAGE.0).child(view(&self.launcher)))
            .child(stage(breve_ui::clipboard::STAGE.0).child(view(&self.clipboard)))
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
            breve,
            wishes,
        };
        let hanging = cx.new(hanging);
        cx.window(Window::new("breve").size(SIZE.0, SIZE.1), hanging);
    });
}
