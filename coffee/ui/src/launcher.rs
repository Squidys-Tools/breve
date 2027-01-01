//! The launcher: a search across the top, what it finds under it, and a footer that names the keys.

use breve_core::Act;
use breve_core::launcher::{Act as On, CARD, HEADER, Item, LIST, Launcher, ROW, SEARCH, SIZE};
use coffee::*;
use model::calc::Answer;
use model::launcher::actions::{Action, primary};
use model::launcher::list::{Section, section_label};
use model::launcher::{Entry, Kind};

use crate::hung::Hung;
use crate::keys::{action, footer, keys, tag};
use crate::palette::{Fields, Follow, Now, STEPS};
use crate::panel::{self, Line, card, field, panel};
use crate::pictures::Pictures;
use crate::style::*;
use crate::{Breve, Icon, icon};

/// The stage it drops onto: its own size, its flares, and its bounce.
pub const STAGE: (f32, f32) = (SIZE.0 + 40.0, SIZE.1 + 90.0);
const FIELDS: Fields = Fields {
    search: "launcher-search",
    panel: "launcher-panel",
    rows: "launcher-rows",
};
const INSET: f32 = 8.0;
const ROUND: f32 = 12.0;
const HINT: &str = "Search for apps, commands and files…";

pub struct LauncherView {
    breve: Entity<Breve>,
    icons: Pictures<String>,
    follow: Follow,
}

type Does = fn(&mut LauncherView, &Event, &mut Cx);

impl LauncherView {
    pub fn new(breve: Entity<Breve>) -> Self {
        Self {
            breve,
            icons: Pictures::default(),
            follow: Follow::default(),
        }
    }

    fn act(&mut self, act: On, cx: &mut Cx) {
        self.breve
            .update(cx, |breve, _| breve.act(Act::Launcher(act)));
    }

    fn follow(&mut self, cx: &mut Cx) {
        let offset = cx.scroll_offset(FIELDS.rows).y;
        let launcher = &self.breve.read(cx).app.launcher;
        let now = Now {
            open: launcher.sheet.is_open(),
            in_panel: launcher.panel.is_some(),
            reveal: launcher.reveal,
            offset,
            to: launcher.in_view(offset),
        };
        self.follow.follow(&FIELDS, now, cx);
    }
}

fn does(act: On) -> impl Fn(&mut LauncherView, &Event, &mut Cx) + 'static {
    move |this, _, cx| this.act(act.clone(), cx)
}

/// The keys that do something to the chosen row without its panel.
const KEYS: [(&str, Action); 7] = [
    ("cmd-o", Action::OpenFileLocation),
    ("cmd-shift-c", Action::CopyPath),
    ("cmd-shift-f", Action::AddFavorite),
    ("cmd-shift-up", Action::MoveUpFavorite),
    ("cmd-shift-down", Action::MoveDownFavorite),
    ("cmd-shift-a", Action::SetAlias),
    ("cmd-shift-enter", Action::SwapUnits),
];

impl View for LauncherView {
    fn render(&mut self, cx: &mut Cx) -> Node {
        self.follow(cx);
        let offset = cx.scroll_offset(FIELDS.rows).y;
        let app = &self.breve.read(cx).app;
        let stage = stack().w(STAGE.0).h(STAGE.1).passthrough();
        if !app.launcher.sheet.is_seen() {
            return stage;
        }
        self.icons.keep(app.launcher.icons());
        let sheet = app.launcher.sheet.spread();
        let hung = Hung::sheet(STAGE.0, SIZE, sheet);
        let mut body = hung
            .body(app)
            .key("launcher")
            .on_key("escape", does(On::Back));
        for (chord, step) in STEPS {
            body = body.on_key(chord, does(On::Step(step)));
        }
        for (chord, action) in KEYS {
            body = body.on_key(chord, move |this: &mut LauncherView, _, cx| {
                let on = match this
                    .breve
                    .read(cx)
                    .app
                    .launcher
                    .actions("")
                    .contains(&action)
                {
                    false if action == Action::AddFavorite => Action::RemoveFavorite,
                    _ => action,
                };
                this.act(On::Do(on), cx);
            });
        }
        let body = body
            .on_key("cmd-k", does(On::Panel))
            .on_key("cmd-enter", does(On::Do(Action::PutAnswerInSearch)))
            .child(
                col()
                    .w(SIZE.0)
                    .h(SIZE.1)
                    .opacity(sheet.shown)
                    .child(search(&app.launcher.query))
                    .child(self.list(&app.launcher, offset))
                    .child(foot(&app.launcher)),
            )
            .children(over(&app.launcher));
        stage.child(body).children(hung.edges(app))
    }
}

fn search(query: &str) -> Node {
    stack()
        .h(SEARCH)
        .shrink(0.0)
        .child(
            row()
                .size_full()
                .px(16)
                .gap(12)
                .items_center()
                .child(icon(Icon::Search, 18.0, DIM))
                .child(
                    input(query)
                        .key(FIELDS.search)
                        .placeholder(HINT)
                        .caret_color(INK)
                        .grow()
                        .size(18)
                        .color(INK)
                        .on_change(|this: &mut LauncherView, e, cx| {
                            this.act(On::Type(e.text.to_owned()), cx);
                        })
                        .on_commit(commit),
                ),
        )
        .child(
            stack()
                .absolute()
                .bottom(0)
                .left(16)
                .right(16)
                .h(1)
                .bg(rgba(0xffffff14)),
        )
}

/// Enter in a field; a field also commits as it loses the keyboard, which says nothing.
fn commit(this: &mut LauncherView, e: &Event, cx: &mut Cx) {
    if e.key == "enter" {
        this.act(On::Enter, cx);
    }
}

impl LauncherView {
    /// Only the rows in sight are built, inside a surface as tall as all of them.
    fn list(&self, launcher: &Launcher, offset: f32) -> Node {
        if launcher.items().is_empty() {
            let none = text("No results").size(14).color(DIM);
            return col().h(LIST).items_center().justify_center().child(none);
        }
        let sight = launcher.in_sight(offset);
        let chosen = launcher.place(launcher.selected).map(|(top, height)| {
            stack()
                .key("chosen")
                .absolute()
                .top(top)
                .left(INSET)
                .right(INSET)
                .h(height)
                .rounded(ROUND)
                .bg(SELECTED)
                .transition(MOVE)
        });
        let items = launcher.items()[sight].iter().map(|(item, top)| {
            let node = match *item {
                Item::Header(section) => header(section),
                Item::Row(at) => self.row(launcher, at),
            };
            node.absolute().top(*top).left(INSET).right(INSET)
        });
        stack()
            .key(FIELDS.rows)
            .h(LIST)
            .shrink(0.0)
            .scroll_y()
            .on_scroll(|this: &mut LauncherView, _, cx| {
                let offset = cx.scroll_offset(FIELDS.rows).y;
                let sight = this.breve.read(cx).app.launcher.in_sight(offset);
                this.act(On::Show(sight), cx);
            })
            .child(
                stack()
                    .w_full()
                    .h(launcher.tall())
                    .child(chosen)
                    .children(items),
            )
    }

    fn row(&self, launcher: &Launcher, at: usize) -> Node {
        let inside = match (launcher.entry(at), &launcher.answer) {
            (Some(entry), _) => self.entry(launcher, entry),
            (None, Some(answer)) => card_of(&launcher.query, answer),
            (None, None) => row(),
        };
        inside
            .rounded(ROUND)
            .on_move(move |this: &mut LauncherView, _, cx| {
                let launcher = &this.breve.read(cx).app.launcher;
                if launcher.selected != at && launcher.panel.is_none() {
                    this.act(On::Point(at), cx);
                }
            })
            .on_click(move |this: &mut LauncherView, _, cx| {
                this.act(On::Point(at), cx);
                this.act(On::Enter, cx);
            })
            .on_right_click(move |this: &mut LauncherView, _, cx| {
                this.act(On::Point(at), cx);
                this.act(On::Panel, cx);
            })
    }

    fn entry(&self, launcher: &Launcher, entry: &Entry) -> Node {
        let glyph = |glyph| {
            row()
                .w(24)
                .h(24)
                .items_center()
                .justify_center()
                .child(icon(glyph, 17.0, DIM))
        };
        let face = match (entry.kind, self.icons.of(&entry.id)) {
            (Kind::App, Some(pixels)) => image(pixels).w(24).h(24).rounded(6),
            (Kind::App, None) => stack().w(24).h(24).rounded(6).bg(FACE),
            (Kind::File, _) => glyph(Icon::File),
            (Kind::Command | Kind::Page, _) => glyph(command(&entry.id)),
        };
        let folder = (entry.path.as_deref())
            .filter(|_| entry.kind == Kind::File)
            .and_then(|path| path.parent());
        let beside = match folder {
            Some(folder) => folder.display().to_string(),
            None => entry.kind.label().to_owned(),
        };
        row()
            .h(ROW)
            .px(10)
            .gap(12)
            .items_center()
            .child(face)
            .child(text(&entry.name).size(15).truncate().grow())
            .child(launcher.alias(entry).map(tag))
            .child(text(beside).size(13).color(DIM).truncate().max_w(220))
    }
}

fn command(id: &str) -> Icon {
    match id.trim_start_matches("breve:") {
        "open ledge" => Icon::Inbox,
        "clear-ledge" => Icon::Delete,
        "stash" => Icon::Stash,
        "player" => Icon::Music,
        "open settings" => Icon::Settings,
        "clipboard" => Icon::Copy,
        "sound" => Icon::VolumeHigh,
        "lock" => Icon::Lock,
        "quit" => Icon::Close,
        _ => Icon::Kits,
    }
}

fn header(section: Section) -> Node {
    row()
        .h(HEADER)
        .pl(8)
        .pb(4)
        .items_end()
        .child(text(section_label(section)).size(12).weight(600).color(DIM))
}

/// The question on the left and its answer on the right.
fn card_of(query: &str, answer: &Answer) -> Node {
    let half = || col().w(300).items_center().justify_center().gap(4);
    let swatch = answer.color.map(|[r, g, b, a]| {
        let color = rgba(u32::from_be_bytes([r, g, b, a]));
        stack().w(22).h(22).rounded(6).border(1, LIT).bg(color)
    });
    let caption = match (&answer.detail, answer.approximate) {
        (Some(detail), true) => Some(format!("≈ {detail}")),
        (Some(detail), false) => Some(detail.clone()),
        (None, true) => Some("Approximately".to_owned()),
        (None, false) => None,
    };
    let result = row()
        .gap(8)
        .items_center()
        .child(swatch)
        .child(text(&answer.shown).size(24).weight(600).truncate());
    row()
        .h(CARD)
        .px(12)
        .items_center()
        .justify_between()
        .child(half().child(text(query.trim()).size(18).color(DIM).truncate()))
        .child(text("→").size(18).color(DIM))
        .child(
            half()
                .child(result)
                .child(caption.map(|line| text(line).size(12).color(DIM).truncate())),
        )
}

fn foot(launcher: &Launcher) -> Node {
    let main = match launcher.entry(launcher.selected) {
        Some(entry) => Some(primary(entry.kind).label(&entry.quick).to_owned()),
        None if launcher.is_answer(launcher.selected) => {
            Some(Action::CopyAnswer.label(&[]).to_owned())
        }
        None => None,
    };
    let held = launcher.panel.is_some();
    let actions = main.into_iter().flat_map(|main| {
        [
            action(&main, &["Enter"], true, false).on_click(does(On::Enter)),
            action("Actions", &["Ctrl", "K"], false, held).on_click(does(On::Panel)),
        ]
    });
    footer(keys(&[]), actions)
}

/// What is over the list: the chosen row's actions or its alias, and a layer a click puts it away by.
fn over(launcher: &Launcher) -> Vec<Node> {
    let Some(open) = &launcher.panel else {
        return Vec::new();
    };
    let entry = launcher.entry(launcher.selected);
    let title = entry.map_or("Calculator", |entry| &entry.name);
    let change: Does = |this, e, cx| this.act(On::Type(e.text.to_owned()), cx);
    let over = if launcher.naming {
        let search = field(FIELDS.panel, &open.search, "Type an alias")
            .on_change(change)
            .on_commit(commit);
        card(&format!("Alias for {title}")).child(panel::foot(search))
    } else {
        let quick = entry.map_or(&[][..], |entry| &entry.quick);
        let actions = launcher.actions(&open.search);
        let lines: Vec<Line> = (actions.iter())
            .map(|action| Line {
                label: action.label(quick),
                keys: action.keys(),
            })
            .collect();
        let search = field(FIELDS.panel, &open.search, "Search for actions")
            .on_change(change)
            .on_commit(commit);
        let point = |this: &mut LauncherView, at, cx: &mut Cx| this.act(On::PointAction(at), cx);
        let run = |this: &mut LauncherView, cx: &mut Cx| this.act(On::Enter, cx);
        panel(title, &lines, open.lit, search, point, run)
    };
    let away = stack()
        .absolute()
        .inset(0)
        .opaque()
        .on_click(does(On::Back));
    vec![away, over]
}
