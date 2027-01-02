//! The stash: a handle and two buttons along the top, then the stack of what it holds over a pill that counts them, or a
//! tile for every file.

use std::path::PathBuf;

use breve_core::stash::{Act as On, CARD, LIST, Of, Rename, STAGE, Stash};
use breve_core::{Act, App};
use coffee::*;
use model::ledge::Item;
use model::stash::{shows_content, stack_depth, summary};

use crate::controls::{CHOICE, list_height};
use crate::drag::{Grab, Pull};
use crate::pictures::Pictures;
use crate::slab::{middle, slab};
use crate::style::*;
use crate::{Breve, Icon, icon};

const GREY: Color = rgb(0x8b8b8b);
/// The handle and the buttons, and room to move it by.
const HEADER: f32 = 52.0;
/// The front of the stack, square.
const FRONT: f32 = 88.0;
const TILE: (f32, f32) = (64.0, 78.0);
const TILES: usize = 4;
const PICTURE: f32 = 48.0;
const FIELD: &str = "stash-name";
const STAGE_KEY: &str = "stash-stage";
const MENU: f32 = 172.0;

pub struct StashView {
    breve: Entity<Breve>,
    pictures: Pictures<PathBuf>,
    grab: Grab,
    pull: Pull,
    /// The file whose name is being typed, once its field has the keyboard.
    typed: Option<PathBuf>,
}

impl StashView {
    pub fn new(breve: Entity<Breve>) -> Self {
        Self {
            breve,
            pictures: Pictures::default(),
            grab: Grab::default(),
            pull: Pull::default(),
            typed: None,
        }
    }

    fn act(&mut self, act: On, cx: &mut Cx) {
        self.breve.update(cx, |breve, _| breve.act(Act::Stash(act)));
    }

    /// The field takes the keyboard as it opens, with the name selected up to its ending.
    fn follow_field(&mut self, cx: &mut Cx) {
        let rename = self.breve.read(cx).app.stash.rename.clone();
        let path = rename.as_ref().map(|rename| rename.path.clone());
        if path != self.typed {
            match &rename {
                Some(rename) => cx.focus_range(FIELD, 0..rename.stem),
                None => cx.blur(),
            }
            self.typed = path;
        }
    }
}

fn does(act: On) -> impl Fn(&mut StashView, &Event, &mut Cx) + 'static {
    move |this, _, cx| this.act(act.clone(), cx)
}

/// Where its menu is on its stage: with its corner where it was called, as far as there is room.
pub fn menu_place(stash: &Stash) -> Option<Rect> {
    let (of, x, y) = stash.menu?;
    let tall = list_height(stash.choices(of).len());
    Some(Rect {
        x: x.clamp(0.0, STAGE.0 - MENU),
        y: y.clamp(0.0, STAGE.1 - tall),
        w: MENU,
        h: tall,
    })
}

impl View for StashView {
    fn render(&mut self, cx: &mut Cx) -> Node {
        self.follow_field(cx);
        let app = &self.breve.read(cx).app;
        let stash = &app.stash;
        let stage = stack().key(STAGE_KEY).w(STAGE.0).h(STAGE.1).passthrough();
        let Some(look) = stash.float.look(STAGE) else {
            return stage;
        };
        self.pictures.keep(stash.pictures());
        let (wide, tall) = if stash.list { LIST } else { CARD };
        let content = middle(look, tall, self.content(stash, wide, tall));
        let glass = slab(app, look.body, look.reach, wide, look.shown, content).key("stash");
        stage.child(glass).child(menu(app))
    }
}

impl StashView {
    fn content(&self, stash: &Stash, wide: f32, tall: f32) -> Node {
        let body = match (stash.files.is_empty(), stash.list) {
            (true, _) => hint(),
            (false, true) => self.tiles(stash),
            (false, false) => self.stack(stash),
        };
        let foot = match &stash.rename {
            Some(rename) => Some(field(rename, wide)),
            None => (!stash.files.is_empty()).then(|| pill(stash)),
        };
        stack()
            .w(wide)
            .h(tall)
            .child(body)
            .child(foot.map(|foot| foot.absolute().left(0).bottom(13).w(wide)))
            .child(header(stash, wide))
    }

    /// The newest in front, and up to two more peeking out over it, smaller and dimmer.
    fn stack(&self, stash: &Stash) -> Node {
        let items = stash.files.items();
        let cards = (0..stack_depth(items.len())).rev().filter_map(|back| {
            let item = items.get(items.len() - 1 - back)?;
            let (side, back) = (FRONT - 12.0 * back as f32, back as f32);
            Some(
                self.picture(item, side)
                    .absolute()
                    .top(60.0 - 7.0 * back)
                    .left((CARD.0 - side) / 2.0)
                    .opacity(1.0 - 0.3 * back)
                    .shadow(Shadow::SMALL),
            )
        });
        let whole = stack()
            .key("stash-stack")
            .absolute()
            .inset(0)
            .cursor(Cursor::Grab)
            .children(cards);
        handed(whole, Of::Stack)
    }

    fn tiles(&self, stash: &Stash) -> Node {
        let tiles: Vec<Node> = (stash.files.items().iter().enumerate())
            .map(|(at, item)| {
                let renamed =
                    (stash.rename.as_ref()).is_some_and(|rename| rename.path == item.path);
                let tile = col()
                    .key(format!("stashed-{}", item.path.display()))
                    .w(TILE.0)
                    .h(TILE.1)
                    .pt(6)
                    .gap(5)
                    .items_center()
                    .rounded(10)
                    .cursor(Cursor::Pointer)
                    .label(item.name())
                    .when(renamed, |n| n.bg(BLUE.alpha(0.33)))
                    .when(!renamed, |n| n.hover(|n| n.bg(FACE)))
                    .child(self.picture(item, PICTURE))
                    .child(
                        text(item.name())
                            .size(BODY)
                            .color(INK)
                            .max_w(TILE.0 - 6.0)
                            .truncate(),
                    )
                    .on_click(does(On::OpenFile(at)));
                handed(tile, Of::File(at))
            })
            .collect();
        let mut tiles = tiles.into_iter();
        let mut lines = Vec::new();
        while tiles.len() > 0 {
            lines.push(row().gap(6).children(tiles.by_ref().take(TILES)));
        }
        col()
            .key("stash-tiles")
            .absolute()
            .top(HEADER)
            .left(13)
            .w(LIST.0 - 20.0)
            .h(LIST.1 - HEADER - 50.0)
            .gap(6)
            .scroll_y()
            .children(lines)
    }

    /// A picture of what is in the file fills a rounded square, and any other stands in one.
    fn picture(&self, item: &Item, side: f32) -> Node {
        let round = side / 8.0;
        match self.pictures.of(&item.path) {
            Some(pixels) if shows_content(item) => image(pixels).w(side).h(side).rounded(round),
            Some(pixels) => image(pixels).w(side).h(side).contain(),
            None => row()
                .w(side)
                .h(side)
                .rounded(round)
                .items_center()
                .justify_center()
                .bg(hue(item.badge_hue()))
                .child(text(item.badge_label()).size(BODY).weight(700).color(INK)),
        }
    }
}

/// Dragged, `of` comes along with the pointer, and a right click opens its menu.
fn handed(node: Node, of: Of) -> Node {
    node.on_drag(move |this: &mut StashView, e, cx| {
        if this.pull.is_far(e) && cx.cancel_drag() {
            this.act(On::DragOut(of), cx);
        }
    })
    .on_right_click(move |this: &mut StashView, e, cx| {
        if let Some(stage) = cx.anchor(STAGE_KEY) {
            let (x, y) = (e.window_pos.x - stage.x, e.window_pos.y - stage.y);
            this.act(On::Menu(Some((of, x, y))), cx);
        }
    })
}

fn header(stash: &Stash, wide: f32) -> Node {
    let at = stash.float.at;
    let side = 13.0 + 28.0 + 4.0;
    let handle = row()
        .key("stash-handle")
        .absolute()
        .top(0)
        .left(side)
        .w(wide - 2.0 * side)
        .h(HEADER)
        .pt(11)
        .justify_center()
        .cursor(Cursor::Grab)
        .child(stack().w(45).h(5).rounded_full().bg(rgba(0xffffff3e)))
        .on_drag(move |this: &mut StashView, e, cx| {
            let (x, y) = this.grab.follow(e, at);
            this.act(On::Put(x, y), cx);
        });
    let corner = |glyph, name: &str, act| {
        round(glyph, 28.0, 14.0, INK)
            .absolute()
            .top(14)
            .label(name)
            .on_click(does(act))
    };
    stack()
        .absolute()
        .top(0)
        .left(0)
        .w(wide)
        .h(HEADER)
        .passthrough()
        .child(handle)
        .child(corner(Icon::Close, "Empty the stash", On::Clear).left(13))
        .child(corner(Icon::ChevronDown, "Put it away", On::Close).right(13))
}

fn hint() -> Node {
    col()
        .absolute()
        .top(62)
        .left(0)
        .w(CARD.0)
        .gap(8)
        .items_center()
        .child(icon(Icon::Inbox, 42.0, GREY))
        .child(text("Drop files here").size(16).weight(600).color(GREY))
}

/// How many, and of what. It opens the list, and closes it.
fn pill(stash: &Stash) -> Node {
    let glyph = if stash.list {
        Icon::ChevronLeft
    } else {
        Icon::ChevronRight
    };
    row().justify_center().child(
        button(
            row()
                .gap(3)
                .items_center()
                .child(
                    text(summary(stash.files.items()))
                        .size(13)
                        .weight(600)
                        .color(GREY),
                )
                .child(icon(glyph, 11.0, GREY)),
        )
        .h(28)
        .pl(12)
        .pr(8)
        .items_center()
        .rounded_full()
        .bg(rgba(0xffffff21))
        .hover(|n| n.bg(LIT))
        .active(|n| n.bg(PRESSED))
        .on_click(does(On::List)),
    )
}

/// The new name, where the pill was, and over it why it can't be one.
fn field(rename: &Rename, wide: f32) -> Node {
    let problem = rename.problem.as_deref();
    let why = problem.map(|why| text(why).size(11).color(ORANGE).truncate());
    col().px(12).gap(4).items_center().child(why).child(
        row()
            .w(wide - 24.0)
            .h(28)
            .px(10)
            .items_center()
            .rounded(8)
            .bg(rgba(0x00000080))
            .border(1.5, if problem.is_some() { ORANGE } else { BLUE })
            .child(
                input(&rename.typed)
                    .key(FIELD)
                    .size(13)
                    .color(INK)
                    .caret_color(INK)
                    .selection_color(BLUE.alpha(0.6))
                    .grow()
                    .on_change(|this: &mut StashView, e, cx| {
                        this.act(On::Type(e.text.to_owned()), cx);
                    })
                    .on_commit(does(On::Commit))
                    .on_key("escape", does(On::Cancel)),
            ),
    )
}

/// What can be done with what was clicked. A press anywhere else on the stage puts it away.
fn menu(app: &App) -> Option<Node> {
    let stash = &app.stash;
    let (of, ..) = stash.menu?;
    let place = menu_place(stash)?;
    let lines = stash.choices(of).into_iter().map(|(choice, label)| {
        row()
            .h(CHOICE)
            .shrink(0.0)
            .px(10)
            .items_center()
            .rounded(8)
            .cursor(Cursor::Pointer)
            .label(label)
            .hover(|n| n.bg(SELECTED))
            .child(text(label).size(BODY).color(INK))
            .on_click(does(On::Choose(choice)))
    });
    let away = stack()
        .absolute()
        .inset(0)
        .opaque()
        .on_press(does(On::Menu(None)))
        .on_right_click(does(On::Menu(None)));
    let list = crate::controls::sheet()
        .absolute()
        .left(place.x)
        .top(place.y)
        .w(MENU)
        .children(lines);
    Some(stack().absolute().inset(0).child(away).child(list))
}
