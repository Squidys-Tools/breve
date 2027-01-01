//! The notch: its body hanging from the top edge, and what shows in it.
//!
//! Its window is a stage that never moves or changes size. The shape springs inside it, so the glass,
//! the rim and the page are always of one frame; the host is told the shape for its blur and for which
//! clicks are the notch's.

use std::time::Instant;

use breve_core::{Act, Event as Heard, Look, Mode, Picture, Pulse, layout};
use coffee::*;
use model::notch::{Notch, SETTLE};
use model::open_cause::OpenCause;
use model::pager::Page;

use crate::{Breve, files, home, kits, line, settings, switch};

/// How far down it is solid black, as a share of its height, and how dark the glass ends below that.
const BLACK_UNTIL: f32 = 0.45;
const GLASS: Color = rgba(0x00000070);
const FROSTED: Color = rgba(0x000000a6);
const RIM: Color = rgba(0xffffff38);
/// How much the glass blurs what is behind it.
const BLUR: f32 = 18.0;

pub struct NotchView {
    pub(crate) breve: Entity<Breve>,
    /// The next tick breve asked for.
    wake: Option<Timer>,
    /// The art as the GPU has it, and the picture that was made from.
    art: Option<(Picture, Pixels)>,
    pub(crate) pictures: files::Pictures,
    /// The file under the pointer, and where a press on one began.
    pub(crate) pointed: Option<usize>,
    /// The pointer is on the notch, and on the page switch under it. They are told apart because one
    /// may say it was entered before the other says it was left.
    on_body: bool,
    on_switch: bool,
}

impl NotchView {
    pub fn new(breve: Entity<Breve>) -> Self {
        Self {
            breve,
            wake: None,
            art: None,
            pictures: files::Pictures::default(),
            pointed: None,
            on_body: false,
            on_switch: false,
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
        self.pictures.keep(&app.ledge);
        let look = app.notch.look();
        let stage = stack().w(layout::STAGE.0).h(layout::STAGE.1).passthrough();
        if look.height < 1.0 {
            (self.on_body, self.on_switch) = (false, false);
            return stage.child(edge());
        }

        let shape = Notch::new(look.width, look.height, true);
        let black = app.settings.is_on(breve_core::settings::Setting::Black);
        let frosted = app.settings.is_on(breve_core::settings::Setting::Frosted);
        let glass = if frosted { FROSTED } else { GLASS };
        let page = app.notch.page();
        let inside = match app.notch.on_screen() {
            Mode::Open => Some(self.page(app, page, look)),
            Mode::Drop if look.page > 0.0 => Some(self.page(app, page, look)),
            Mode::Drop => Some(line::line(app, self.art.as_ref().map(|(_, art)| art), look)),
            Mode::Hidden => None,
        };
        let left = (layout::STAGE.0 - look.width) / 2.0;
        let body = stack()
            .key("notch")
            .absolute()
            .left(left)
            .top(-look.lift)
            .w(look.width)
            .h(look.height)
            .corners(0, 0, shape.radius, shape.radius)
            .clip()
            .opaque()
            .when(!black, |n| n.backdrop_blur(BLUR))
            .bg_gradient(fill(look, if black { Color::BLACK } else { glass }))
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
                Phase::Began => this.hear(Heard::Drag(true), cx),
                Phase::Ended => this.hear(Heard::Drag(false), cx),
                _ => {}
            });
        stage
            .child(switch::switch(app, look))
            .child(body)
            .children(ears(look, shape.ear))
            .child((!black).then(|| rim(look, shape.radius)))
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

/// Hidden, the notch is only the top row of the screen above where it hangs.
fn edge() -> Node {
    stack()
        .absolute()
        .center_x()
        .top(0)
        .w(layout::DROP.0)
        .h(2)
        .on_hover(|this: &mut NotchView, e, cx| this.hear(Heard::Edge(e.value > 0.0), cx))
        .on_drag_over(|this: &mut NotchView, e, cx| {
            if e.phase == Phase::Began {
                this.hear(Heard::Drag(true), cx);
            }
        })
}

/// Black at the edge, giving way to glass. The black is measured on the height the notch is growing to,
/// so the glass rises out of it rather than the black sliding down.
fn fill(look: Look, glass: Color) -> Gradient {
    let height = look.height.max(1.0);
    let black = (look.reach * BLACK_UNTIL).max(layout::LINE).min(look.reach);
    let risen = if look.reach > black {
        ((height - black) / (look.reach - black)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let floor = Color::BLACK.alpha(1.0 - risen * (1.0 - glass.a));
    Gradient::linear(
        180.0,
        &[((black / height).min(1.0), Color::BLACK), (1.0, floor)],
    )
}

/// The flares either side where the notch meets the edge: softer than a circle, as a MacBook's are.
fn ears(look: Look, ear: f32) -> [Node; 2] {
    let middle = layout::STAGE.0 / 2.0;
    [-1.0, 1.0].map(|side: f32| {
        let inner = middle + side * look.width / 2.0;
        canvas(move |c, b| {
            let edge = if side < 0.0 { b.x + b.w } else { b.x };
            let out = |x: f32, y: f32| pt(edge + side * x * ear, b.y + y * ear);
            let mut path = Path::new();
            path.move_to(out(1.0, 0.0))
                .line_to(out(0.0, 0.0))
                .line_to(out(0.0, 1.0))
                .cubic_to(out(0.0, 0.5), out(0.5, 0.0), out(1.0, 0.0))
                .close();
            c.fill(&path, Color::BLACK);
        })
        .absolute()
        .left(if side < 0.0 { inner - ear } else { inner })
        .top(-look.lift)
        .w(ear)
        .h(ear)
    })
}

/// The light along the bottom edge, fading out up the sides to where the notch is black.
fn rim(look: Look, radius: f32) -> Node {
    let from = (look.reach * BLACK_UNTIL)
        .max(layout::LINE)
        .min(look.height);
    let tall = (look.height - from).max(radius).min(look.height);
    stack()
        .absolute()
        .left((layout::STAGE.0 - look.width) / 2.0)
        .top(look.height - tall - look.lift)
        .w(look.width)
        .h(tall)
        .passthrough()
        .clip()
        .fade_edges(tall, 0, 0, 0)
        .child(
            stack()
                .absolute()
                .bottom(0)
                .w(look.width)
                .h(look.height)
                .corners(0, 0, radius, radius)
                .border_l(1, RIM)
                .border_r(1, RIM)
                .border_b(1, RIM),
        )
}
