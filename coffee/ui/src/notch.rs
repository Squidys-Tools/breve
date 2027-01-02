//! The notch: its body hanging from the top edge, and what shows in it.
//!
//! Its window is a stage that never moves or changes size. The shape springs inside it, so the glass,
//! the rim and the page are always of one frame; the host is told the shape for its blur and for which
//! clicks are the notch's.

use std::path::PathBuf;
use std::time::Instant;

use breve_core::{Act, Event as Heard, Look, Mode, Picture, Pulse, layout};
use coffee::*;
use model::notch::SETTLE;
use model::open_cause::OpenCause;
use model::pager::Page;

use crate::drag::{Pull, is_from_outside};
use crate::hung::Hung;
use crate::pictures::Pictures;
use crate::{Acts, Breve, files, home, kits, line, settings, switch};

/// Hidden, the notch is only the top row of the screen above where it hangs.
pub const EDGE: (f32, f32) = (layout::DROP.0, 2.0);

/// The shape it is, or nothing while it is hidden.
pub fn hung(look: Look) -> Option<Hung> {
    (look.height >= 1.0).then_some(Hung {
        stage: layout::STAGE.0,
        width: look.width,
        height: look.height,
        lift: look.lift,
        reach: look.reach,
    })
}

pub struct NotchView {
    pub(crate) breve: Entity<Breve>,
    /// The next tick breve asked for.
    wake: Option<Timer>,
    /// The art as the GPU has it, and the picture that was made from.
    art: Option<(Picture, Pixels)>,
    pub(crate) pictures: Pictures<PathBuf>,
    /// The file under the pointer, and where a press on one began.
    pub(crate) pointed: Option<usize>,
    /// The pointer is on the notch, and on the page switch under it. They are told apart because one
    /// may say it was entered before the other says it was left.
    on_body: bool,
    on_switch: bool,
    /// The player is being pulled out by its art.
    pub(crate) pulled: bool,
    pub(crate) pull: Pull,
}

impl Acts for NotchView {
    fn act(&mut self, act: Act, cx: &mut Cx) {
        NotchView::act(self, act, cx);
    }
}

impl NotchView {
    pub fn new(breve: Entity<Breve>) -> Self {
        Self {
            breve,
            wake: None,
            art: None,
            pictures: Pictures::default(),
            pointed: None,
            on_body: false,
            on_switch: false,
            pulled: false,
            pull: Pull::default(),
        }
    }

    pub(crate) fn act(&mut self, act: Act, cx: &mut Cx) {
        self.breve.update(cx, |breve, _| breve.act(act));
    }

    fn hear(&mut self, event: Heard, cx: &mut Cx) {
        self.breve.update(cx, |breve, _| breve.hear(event));
    }

    pub(crate) fn over_switch(&mut self, over: bool, cx: &mut Cx) {
        self.on_switch = over;
        self.hear(Heard::Over(self.on_body || over), cx);
    }

    /// Tick breve, and see to it that the next tick comes when it asked for one.
    fn beat(&mut self, cx: &mut Cx) {
        let pulse = self.breve.update(cx, |breve, _| breve.beat());
        self.wake = match pulse {
            Pulse::Frame => {
                let this = cx.entity::<NotchView>();
                cx.next_frame(&this);
                None
            }
            Pulse::At(at) => {
                let this = cx.entity::<NotchView>();
                let wait = at.saturating_duration_since(Instant::now());
                Some(cx.after(wait, &this, |_: &mut NotchView, _| {}))
            }
            Pulse::Rest => None,
        };
    }

    fn keep_art(&mut self, cx: &mut Cx) {
        let art = self.breve.read(cx).app.player.art.clone();
        let same = match (&self.art, &art) {
            (Some((kept, _)), Some(art)) => kept.is(art),
            (kept, art) => kept.is_none() && art.is_none(),
        };
        if !same {
            self.art = art.map(|art| {
                let pixels = Pixels::new(art.width, art.height, 2.0, art.bgra.to_vec());
                (art, pixels)
            });
        }
    }
}

/// Turns a press into an act of breve's.
pub(crate) fn does(act: Act) -> impl Fn(&mut NotchView, &Event, &mut Cx) + 'static {
    move |this, _, cx| this.act(act.clone(), cx)
}

impl View for NotchView {
    fn render(&mut self, cx: &mut Cx) -> Node {
        self.beat(cx);
        self.keep_art(cx);
        let app = &self.breve.read(cx).app;
        self.pictures.keep(app.ledge.pictures());
        let look = app.notch.look();
        let stage = stack().w(layout::STAGE.0).h(layout::STAGE.1).passthrough();
        let Some(hung) = hung(look) else {
            (self.on_body, self.on_switch) = (false, false);
            return stage.child(edge());
        };
        let page = app.notch.page();
        let inside = match app.notch.on_screen() {
            Mode::Open => Some(self.page(app, page, look)),
            Mode::Drop if look.page > 0.0 => Some(self.page(app, page, look)),
            Mode::Drop => Some(line::line(app, self.art.as_ref().map(|(_, art)| art), look)),
            Mode::Hidden => None,
        };
        let body = (hung.body(app))
            .key("notch")
            .child(inside)
            .on_hover(|this: &mut NotchView, e, cx| {
                this.on_body = e.value > 0.0;
                this.hear(Heard::Over(this.on_body || this.on_switch), cx);
            })
            .on_click(|this: &mut NotchView, _, cx| {
                if this.breve.read(cx).app.notch.mode() != Mode::Open {
                    this.act(Act::Open(OpenCause::Opened), cx);
                }
            })
            .on_wheel(|this: &mut NotchView, e, cx| {
                this.act(
                    Act::Swipe {
                        dx: e.delta.x,
                        dy: e.delta.y,
                    },
                    cx,
                );
            })
            .on_drop(|this: &mut NotchView, e, cx| {
                this.hear(Heard::Dropped(e.paths.iter().map(Into::into).collect()), cx);
            })
            .on_drag_over(|this: &mut NotchView, e, cx| match e.phase {
                _ if !is_from_outside(e) => {}
                Phase::Began => this.hear(Heard::Drag(true), cx),
                Phase::Ended => this.hear(Heard::Drag(false), cx),
                _ => {}
            });
        stage
            .child(switch::switch(app, look))
            .child(body)
            .children(hung.edges(app))
    }
}

impl NotchView {
    /// The page that is up, at its own size whatever the notch's is: the notch shows it, and never
    /// squeezes it.
    fn page(&self, app: &breve_core::App, page: Page, look: Look) -> Node {
        let (width, height) = match page {
            Page::Home => layout::OPEN,
            Page::Ledge => layout::LEDGE,
            Page::Kits => layout::page(page, &app.kits, 0),
            Page::Settings => layout::SETTINGS,
        };
        let inside = match page {
            Page::Home => home::home(app, self.art.as_ref().map(|(_, art)| art)),
            Page::Ledge => files::files(app, &self.pictures, self.pointed),
            Page::Kits => kits::kits(app),
            Page::Settings => settings::settings(app),
        };
        let gone = (look.turn.abs() / 60.0).min(0.7);
        col()
            .key(format!("page-{}", page.index()))
            .absolute()
            .left((look.width - width) / 2.0 + look.turn)
            .top(-SETTLE * (1.0 - look.page))
            .w(width)
            .h(height)
            .opacity(look.page * (1.0 - gone))
            .child(inside)
    }
}

fn edge() -> Node {
    stack()
        .absolute()
        .center_x()
        .top(0)
        .w(EDGE.0)
        .h(EDGE.1)
        .on_hover(|this: &mut NotchView, e, cx| this.hear(Heard::Edge(e.value > 0.0), cx))
        .on_drag_over(|this: &mut NotchView, e, cx| {
            if e.phase == Phase::Began && is_from_outside(e) {
                this.hear(Heard::Drag(true), cx);
            }
        })
}
