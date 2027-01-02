//! The floating player: the art, the title and play/pause, or the notch's own player, or that under a large cover.

use breve_core::floating::{ART, Act as On, COVER, MINI_ART, PAD, STAGE, TITLES, dims};
use breve_core::player::Press;
use breve_core::{Act, App};
use coffee::*;
use model::player::Size;

use crate::drag::Grab;
use crate::pictures::Pictures;
use crate::playing::{bars, buttons, key, picture, timeline, titles};
use crate::slab::{middle, slab};
use crate::style::*;
use crate::{Acts, Breve, Icon, icon};

const SMALL_BUTTON: f32 = 28.0;

pub struct PlayerView {
    breve: Entity<Breve>,
    art: Pictures<()>,
    grab: Grab,
}

impl PlayerView {
    pub fn new(breve: Entity<Breve>) -> Self {
        Self {
            breve,
            art: Pictures::default(),
            grab: Grab::default(),
        }
    }
}

impl Acts for PlayerView {
    fn act(&mut self, act: Act, cx: &mut Cx) {
        self.breve.update(cx, |breve, _| breve.act(act));
    }
}

fn does(act: On) -> impl Fn(&mut PlayerView, &Event, &mut Cx) + 'static {
    move |this, _, cx| this.act(Act::Floating(act.clone()), cx)
}

impl View for PlayerView {
    fn render(&mut self, cx: &mut Cx) -> Node {
        let app = &self.breve.read(cx).app;
        let stage = stack().w(STAGE.0).h(STAGE.1).passthrough();
        let floating = &app.floating;
        let Some(look) = floating.float.look(STAGE) else {
            return stage;
        };
        self.art.keep(app.player.art.iter().map(|art| (&(), art)));
        let art = self
            .art
            .of(&())
            .filter(|_| app.player.playing.card().is_some());
        let size = floating.size;
        let (wide, tall) = dims(size);
        let content = match size {
            Size::Mini => mini(app, art),
            Size::Player | Size::Expanded => full(app, art, size),
        };
        let content = middle(look, tall, content.w(wide).h(tall));
        let at = floating.float.at;
        let glass = slab(app, look.body, look.reach, wide, look.shown, content)
            .key("player")
            .on_hover(|this: &mut PlayerView, e, cx| {
                this.act(Act::Floating(On::Over(e.value > 0.0)), cx);
            })
            .on_wheel(|this: &mut PlayerView, e, cx| {
                let (dx, dy) = (e.delta.x, e.delta.y);
                this.act(Act::Floating(On::Scroll { dx, dy }), cx);
            })
            // By anything on it but its buttons and its bar.
            .on_drag(move |this: &mut PlayerView, e, cx| {
                let (x, y) = this.grab.follow(e, at);
                this.act(Act::Floating(On::Put(x, y)), cx);
            });
        stage.child(glass)
    }
}

fn mini(app: &App, art: Option<&Pixels>) -> Node {
    let card = app.player.playing.card();
    let playing = card.is_some_and(|card| card.playing);
    let can = card.is_some_and(|card| card.controls.play_pause);
    let (glyph, name) = match playing {
        true => (Icon::Pause, "Pause"),
        false => (Icon::Play, "Play"),
    };
    row()
        .pl(8)
        .pr(6)
        .gap(10)
        .items_center()
        .child(picture(art, MINI_ART, 10.0))
        .child(titles(app, 13.0, 12.0, ""))
        .child(
            row()
                .items_center()
                .child(key::<PlayerView>(
                    Press::PlayPause,
                    glyph,
                    INK,
                    can,
                    (36.0, 22.0),
                    name,
                ))
                .child(resize(Size::Player, Icon::Resize, "Larger"))
                .child(close()),
        )
}

fn full(app: &App, art: Option<&Pixels>, size: Size) -> Node {
    let wide = dims(size).0 - 2.0 * PAD;
    let line = |height: f32| row().h(height).gap(12).items_center();
    let bars = bars(app, 22.0, 4.0);
    let top = match size {
        Size::Expanded => col()
            .pt(PAD)
            .gap(14)
            .child(picture(art, COVER, 16.0))
            .child(line(TITLES).child(titles(app, 16.0, 13.0, "")).child(bars)),
        Size::Mini | Size::Player => line(ART)
            .mt(14)
            .child(picture(art, ART, 10.0))
            .child(titles(app, TITLE, 13.0, ""))
            .child(bars),
    };
    let modes = app
        .player
        .playing
        .card()
        .is_some_and(|card| card.controls.shuffle.is_some() || card.controls.repeat.is_some());
    let sizes = row()
        .absolute()
        .right(-8)
        .top(4)
        .child(
            size.shrink()
                .map(|size| resize(size, Icon::Shrink, "Smaller")),
        )
        .child(size.grow().map(|size| resize(size, Icon::Resize, "Larger")));
    let each = if modes { 40.0 } else { 48.0 };
    let keys = stack()
        .w(wide)
        .mt(10)
        .child(buttons::<PlayerView>(app, each).w(wide))
        .child(close().absolute().left(-8).top(4))
        .child(sizes);
    col()
        .px(PAD)
        .child(top)
        .child(timeline::<PlayerView>(app, "floating-seek", wide).mt(6))
        .child(keys.mt(4))
}

/// One of its own buttons, quieter than the song's.
fn small(glyph: Icon, name: &str) -> Node {
    button(icon(glyph, 15.0, DIM))
        .w(SMALL_BUTTON)
        .h(SMALL_BUTTON)
        .shrink(0.0)
        .items_center()
        .justify_center()
        .rounded(8)
        .hover(|n| n.bg(FACE))
        .label(name)
}

fn close() -> Node {
    small(Icon::Close, "Put the player away").on_click(does(On::Close))
}

fn resize(size: Size, glyph: Icon, name: &str) -> Node {
    small(glyph, name).on_click(does(On::Resize(size)))
}
