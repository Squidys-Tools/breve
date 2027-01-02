//! Transform's panel: the files, a tile for each thing that can be done with them, what that asks, and the button.

use std::path::PathBuf;

use breve_core::transform::{
    Act as On, Choice, Control, FILES, Field, GAP, HEADER, NOTE, OPTION, OPTION_GAP, OPTION_PAD,
    PAD, PROBLEM, Row, STAGE, TILE, TILE_GAP, TILES, Transform, WIDTH, labels, name,
};
use breve_core::{Act, App};
use coffee::*;
use model::transform::{Action, actions, size, summary};

use crate::controls::{self, go, list_height, menu_button, segments, slider, well};
use crate::pictures::Pictures;
use crate::slab::slab;
use crate::style::*;
use crate::{Breve, Icon, cards, clip, icon};

const WIDE: f32 = WIDTH - 2.0 * PAD;
const PICTURE: f32 = 44.0;
/// Small words low in the panel, where the glass is clearest.
pub const SOFT: Color = rgba(0xffffffcc);

pub struct TransformView {
    breve: Entity<Breve>,
    pub(crate) pictures: Pictures<PathBuf>,
    pub(crate) frames: Pictures<usize>,
    /// What a drag of the panel has to take from where the pointer is on the screen.
    grabbed: Option<Point>,
    /// The end of the clip's range that is being dragged.
    pub(crate) pulled: Option<breve_core::transform::End>,
}

impl TransformView {
    pub fn new(breve: Entity<Breve>) -> Self {
        Self {
            breve,
            pictures: Pictures::default(),
            frames: Pictures::default(),
            grabbed: None,
            pulled: None,
        }
    }

    pub(crate) fn act(&mut self, act: On, cx: &mut Cx) {
        self.breve
            .update(cx, |breve, _| breve.act(Act::Transform(act)));
    }
}

pub(crate) fn does(act: On) -> impl Fn(&mut TransformView, &Event, &mut Cx) + 'static {
    move |this, _, cx| this.act(act.clone(), cx)
}

impl View for TransformView {
    fn render(&mut self, cx: &mut Cx) -> Node {
        let app = &self.breve.read(cx).app;
        let transform = &app.transform;
        let stage = stack().w(STAGE.0).h(STAGE.1).passthrough();
        self.pictures.keep(transform.pictures());
        let clip = transform
            .clip
            .iter()
            .flat_map(|clip| clip.frames.iter().enumerate());
        let frames: Vec<_> = clip.collect();
        self.frames
            .keep(frames.iter().map(|(at, frame)| (at, *frame)));
        if let Some(cards) = &transform.cards {
            return stage.child(cards::cards(cards, &self.pictures));
        }
        let Some(look) = transform.look() else {
            return stage;
        };
        let content = self.content(app);
        let panel = slab(app, look.body, look.reach, WIDTH, look.shown, content).key("transform");
        stage.child(panel)
    }
}

/// Have `root`, which everything else is in, take the panel's keys: they are its own with no field of it in use, and then
/// nothing in it has the keyboard. What is in use takes them first.
pub fn transform_keys<V: 'static>(root: Node, breve: Entity<Breve>) -> Node {
    let keys = [("escape", On::Close), ("enter", On::Run)];
    keys.into_iter().fold(root, |root, (key, act)| {
        root.on_key(key, move |_: &mut V, _, cx| {
            let is_open = breve.read(cx).app.transform.look().is_some();
            if is_open {
                breve.update(cx, |breve, _| breve.act(Act::Transform(act.clone())));
            }
        })
    })
}

fn glyph(action: Action) -> Icon {
    match action {
        Action::Compress => Icon::Compress,
        Action::Convert => Icon::Convert,
        Action::Resize => Icon::Resize,
        Action::Trim => Icon::Trim,
        Action::MakeGif => Icon::Gif,
        Action::RemoveBackground => Icon::RemoveBackground,
        Action::Rotate => Icon::Rotate,
        Action::RemoveMetadata => Icon::RemoveMetadata,
        Action::CombinePdf => Icon::Combine,
        Action::Zip => Icon::Zip,
        Action::Rename => Icon::Rename,
    }
}

impl TransformView {
    fn content(&self, app: &App) -> Node {
        let transform = &app.transform;
        let (label, ready) = transform.button();
        let run = go(&label, ready).when(ready, |n| n.on_click(does(On::Run)));
        col()
            .p(PAD)
            .gap(GAP)
            .child(header(transform))
            .child(self.files(transform))
            .child(tiles(transform))
            .child(self.options(transform))
            .child(transform.problem.as_deref().map(problem))
            .child(run)
    }

    fn files(&self, transform: &Transform) -> Node {
        let many = transform.files.len() > 1;
        let files = transform.files.iter().enumerate().map(|(at, file)| {
            let picture = match self.pictures.of(&file.path) {
                Some(pixels) => image(pixels).w(TILE.0).h(PICTURE).rounded(10),
                None => well_for(icon(Icon::File, 20.0, DIM)),
            };
            let remove = many.then(|| {
                row()
                    .absolute()
                    .top(-4)
                    .right(-4)
                    .w(16)
                    .h(16)
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(rgb(0x3a3a3c))
                    .cursor(Cursor::Pointer)
                    .label(format!("Remove {}", name(&file.path)))
                    .child(icon(Icon::Close, 10.0, INK))
                    .on_click(does(On::Remove(at)))
            });
            let bytes = if file.bytes > 0 {
                size(file.bytes)
            } else {
                String::new()
            };
            stack()
                .shrink(0.0)
                .child(
                    col()
                        .w(TILE.0)
                        .items_center()
                        .child(picture)
                        .child(caption(&name(&file.path)).mt(5))
                        .child(text(bytes).size(SMALL).color(DIM)),
                )
                .child(remove)
        });
        let add = col()
            .w(TILE.0)
            .shrink(0.0)
            .items_center()
            .cursor(Cursor::Pointer)
            .label("Add files")
            .child(well_for(icon(Icon::Add, 20.0, INK)).hover(|n| n.bg(LIT)))
            .child(caption("Add").mt(5))
            .on_click(does(On::Add));
        row()
            .key("transform-files")
            .h(FILES)
            .w(WIDE)
            .pt(4)
            .gap(4)
            .scroll_x()
            .children(files)
            .child(add)
    }

    fn options(&self, transform: &Transform) -> Node {
        let kind = transform.kind();
        let rows = transform.rows();
        // How far down each row is, for the list that one of them opens.
        let mut top = OPTION_PAD;
        let mut opened = None;
        let drawn: Vec<Node> = (rows.iter())
            .map(|row| {
                let at = top;
                top += OPTION_GAP;
                match row {
                    Row::Option(label, controls) => {
                        top += OPTION;
                        let open = controls.iter().find_map(|control| match control {
                            Control::Menu(choice) if transform.list == Some(*choice) => {
                                Some(*choice)
                            }
                            _ => None,
                        });
                        if let Some(choice) = open {
                            opened = Some((choice, at));
                        }
                        option(transform, label, controls)
                    }
                    Row::Range => {
                        let strip = clip::range(transform, &self.frames);
                        top += clip::TALL;
                        strip
                    }
                    Row::Note(words, lines) => {
                        top += NOTE * f32::from(*lines);
                        note(words, *lines)
                    }
                }
            })
            .collect();
        let list = opened.map(|(choice, at)| {
            let labels = labels(choice, kind);
            let chosen = transform.options.chosen(choice, kind);
            let pick = move |this: &mut TransformView, index, cx: &mut Cx| {
                this.act(On::Choose(choice, index), cx);
            };
            // Up over the tiles if it is long, with the chosen line where the button is if it can be.
            let above =
                (chosen as f32 * controls::CHOICE).max(at + list_height(labels.len()) - top - GAP);
            controls::list(labels, chosen, pick)
                .absolute()
                .right(PAD - 4.0)
                .top(at - above)
        });
        stack()
            .w(WIDE)
            .child(
                col()
                    .w(WIDE)
                    .px(PAD)
                    .py(OPTION_PAD)
                    .gap(OPTION_GAP)
                    .rounded(12)
                    .bg(rgba(0xffffff0d))
                    .children(drawn),
            )
            .child(list)
    }
}

/// The panel's name and what is in it. The panel moves by it.
fn header(transform: &Transform) -> Node {
    let dragged = transform.dragged;
    let bytes = transform.files.iter().map(|file| file.bytes).sum();
    let badge = row()
        .absolute()
        .right(3)
        .bottom(3)
        .w(14)
        .h(14)
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(INK)
        .child(icon(Icon::Convert, 10.0, controls::ON_WHITE));
    let page = stack()
        .w(HEADER)
        .h(HEADER)
        .rounded(10)
        .bg(FACE)
        .child(
            stack()
                .absolute()
                .left(7)
                .top(7)
                .child(icon(Icon::File, 22.0, INK)),
        )
        .child(badge);
    let words = col()
        .grow()
        .child(text("Transform").size(TITLE).weight(600).color(INK))
        .child(
            text(summary(&transform.kinds(), bytes))
                .size(BODY)
                .color(DIM),
        );
    row()
        .h(HEADER)
        .gap(10)
        .items_center()
        .child(page)
        .child(words)
        .child(
            round(Icon::Close, 28.0, 14.0, INK)
                .label("Close")
                .on_click(does(On::Close)),
        )
        // The panel goes with the pointer, so where that is in the panel says nothing.
        .on_drag(move |this: &mut TransformView, e, cx| {
            let at = e.window_pos;
            let from = *this.grabbed.get_or_insert(Point {
                x: at.x - dragged.0,
                y: at.y - dragged.1,
            });
            this.act(On::Drag(at.x - from.x, at.y - from.y), cx);
            if e.phase == Phase::Ended {
                this.grabbed = None;
            }
        })
}

fn tiles(transform: &Transform) -> Node {
    let tiles: Vec<Node> = (actions(&transform.kinds()).into_iter())
        .map(|action| {
            let chosen = transform.action == Some(action);
            let face = well_for(icon(
                glyph(action),
                22.0,
                if chosen { controls::ON_WHITE } else { INK },
            ));
            let face = match chosen {
                true => face.bg(INK),
                false => face.hover(|n| n.bg(LIT)),
            };
            col()
                .w(TILE.0)
                .h(TILE.1)
                .gap(6)
                .items_center()
                .cursor(Cursor::Pointer)
                .ax_selected(chosen)
                .label(action.label())
                .child(face)
                .child(caption(action.label()).when(!chosen, |n| n.color(rgba(0xffffffc7))))
                .on_click(does(On::Pick(action)))
        })
        .collect();
    let mut tiles = tiles.into_iter();
    let mut lines = Vec::new();
    while tiles.len() > 0 {
        let line: Vec<Node> = tiles.by_ref().take(TILES).collect();
        lines.push(
            row()
                .gap((WIDE - TILES as f32 * TILE.0) / (TILES as f32 - 1.0))
                .children(line),
        );
    }
    col().gap(TILE_GAP).children(lines)
}

/// What a picture, or an icon in its place, sits in.
fn well_for(inside: Node) -> Node {
    row()
        .w(TILE.0)
        .h(PICTURE)
        .items_center()
        .justify_center()
        .rounded(10)
        .bg(rgba(0xffffff14))
        .child(inside)
}

/// The small line under a tile.
fn caption(words: &str) -> Node {
    text(words)
        .size(SMALL + 1.0)
        .weight(500)
        .color(INK)
        .max_w(TILE.0)
        .truncate()
}

fn note(words: &str, lines: u8) -> Node {
    text(words)
        .size(BODY)
        .line_height(NOTE / BODY)
        .h(NOTE * f32::from(lines))
        .lines(u16::from(lines))
        .color(SOFT)
}

fn problem(why: &str) -> Node {
    let badge = row()
        .w(16)
        .h(16)
        .shrink(0.0)
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(RED)
        .child(icon(Icon::Close, 10.0, INK));
    row().h(PROBLEM).gap(8).child(badge).child(
        text(why)
            .size(BODY)
            .line_height(NOTE / BODY)
            .lines(2)
            .color(INK)
            .grow(),
    )
}

/// One row: its name, and its controls at the far side.
fn option(transform: &Transform, label: &str, controls: &[Control]) -> Node {
    let controls = controls
        .iter()
        .map(|control| self::control(transform, *control));
    row()
        .h(OPTION)
        .gap(12)
        .items_center()
        .justify_between()
        .child(text(label).size(13).color(INK).shrink(0.0))
        .child(row().gap(6).items_center().children(controls))
}

fn control(transform: &Transform, control: Control) -> Node {
    let (options, kind) = (&transform.options, transform.kind());
    let chosen = |choice: Choice| options.chosen(choice, kind);
    match control {
        Control::Segments(choice) => segments(
            labels(choice, kind),
            chosen(choice),
            move |this: &mut TransformView, at, cx| this.act(On::Choose(choice, at), cx),
        ),
        Control::Menu(choice) => menu_button(
            labels(choice, kind)[chosen(choice)],
            transform.list == Some(choice),
        )
        .on_click(does(On::List(Some(choice)))),
        Control::Quality => {
            let share = (options.quality - 0.1) / 0.9;
            row()
                .gap(8)
                .items_center()
                .child(slider(
                    "quality",
                    116.0,
                    share,
                    |this: &mut TransformView, share, cx| {
                        this.act(On::Quality(0.1 + share * 0.9), cx);
                    },
                ))
                .child(
                    words(format!("{:.0}%", options.quality * 100.0))
                        .font(Font::TABULAR)
                        .w(34),
                )
        }
        Control::Field(field) => {
            let (key, hint, width) = match field {
                Field::ZipName => ("zip-name", "Archive", 150.0),
                Field::Rename => ("rename", "Name", 190.0),
                Field::Width => ("width", "Width", 56.0),
                Field::Height => ("height", "Height", 56.0),
            };
            let line = input(options.typed(field))
                .key(key)
                .placeholder(hint)
                .on_change(move |this: &mut TransformView, e, cx| {
                    this.act(On::Type(field, e.text.to_owned()), cx);
                })
                .on_commit(does(On::Run));
            well(line, width)
        }
        Control::Words(words) => text(words).size(BODY).color(SOFT),
    }
}
