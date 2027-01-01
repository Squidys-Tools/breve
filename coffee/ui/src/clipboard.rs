//! The clipboard palette: what was copied down the left, by day, and the one it is on beside it.

use breve_core::clipboard::{Act as On, Clipboard, HEADER, Item, LIST, Of, ROW, SEARCH, SIZE};
use breve_core::{Act, App};
use coffee::*;
use model::clip_actions::Action;
use model::clip_kind::{self, Kind};
use model::clip_list::{short_ago, title};
use model::clipboard::{Content, Entry};

use crate::hung::Hung;
use crate::keys::{action, footer};
use crate::palette::{Fields, Follow, Now, STEPS};
use crate::panel::{Line, field, panel};
use crate::pictures::Pictures;
use crate::style::*;
use crate::{Breve, Icon, clip_detail, icon};

/// The stage it drops onto: its own size, its flares, and its bounce.
pub const STAGE: (f32, f32) = (SIZE.0 + 40.0, SIZE.1 + 90.0);
const FIELDS: Fields = Fields {
    search: "clipboard-search",
    panel: "clipboard-panel",
    rows: "clipboard-rows",
};
pub const PAD: f32 = 10.0;
const ROUND: f32 = 12.0;
/// One side of the All and Pinned switch.
const OPTION: (f32, f32) = (60.0, 24.0);
/// What is chosen there, and the ink on it.
const PILL: Color = rgb(0xf2f2f2);
const ON_PILL: Color = rgb(0x1c1c1e);

pub struct ClipboardView {
    breve: Entity<Breve>,
    pictures: Pictures<Of>,
    follow: Follow,
}

type Does = fn(&mut ClipboardView, &Event, &mut Cx);

impl ClipboardView {
    pub fn new(breve: Entity<Breve>) -> Self {
        Self {
            breve,
            pictures: Pictures::default(),
            follow: Follow::default(),
        }
    }

    fn act(&mut self, act: On, cx: &mut Cx) {
        self.breve
            .update(cx, |breve, _| breve.act(Act::Clipboard(act)));
    }

    fn follow(&mut self, cx: &mut Cx) {
        let offset = cx.scroll_offset(FIELDS.rows).y;
        let clipboard = &self.breve.read(cx).app.clipboard;
        let now = Now {
            open: clipboard.sheet.is_open(),
            in_panel: clipboard.panel.is_some(),
            reveal: clipboard.reveal,
            offset,
            to: clipboard.in_view(offset),
        };
        self.follow.follow(&FIELDS, now, cx);
    }
}

fn does(act: On) -> impl Fn(&mut ClipboardView, &Event, &mut Cx) + 'static {
    move |this, _, cx| this.act(act.clone(), cx)
}

/// Does the first of these that can be done: a thing and its reverse share their keys.
fn either(one: Action, other: Action) -> impl Fn(&mut ClipboardView, &Event, &mut Cx) + 'static {
    move |this, _, cx| {
        let can = this.breve.read(cx).app.clipboard.actions("").contains(&one);
        this.act(On::Do(if can { one } else { other }), cx);
    }
}

impl View for ClipboardView {
    fn render(&mut self, cx: &mut Cx) -> Node {
        self.follow(cx);
        let app = &self.breve.read(cx).app;
        let clipboard = &app.clipboard;
        let stage = stack().w(STAGE.0).h(STAGE.1).passthrough();
        if !clipboard.sheet.is_seen() {
            return stage;
        }
        self.pictures.keep(clipboard.pictures());
        let sheet = clipboard.sheet.spread();
        let hung = Hung::sheet(STAGE.0, SIZE, sheet);
        let mut body = hung
            .body(app)
            .key("clipboard")
            .on_key("escape", does(On::Back));
        for (chord, step) in STEPS {
            body = body.on_key(chord, does(On::Step(step)));
        }
        let body = body
            .on_key("tab", does(On::Pinned(!clipboard.pinned_only)))
            .on_key("cmd-k", does(On::Panel))
            .on_key("cmd-enter", does(On::Do(Action::Copy)))
            .on_key("shift-enter", either(Action::Mark, Action::Unmark))
            .on_key("cmd-p", either(Action::Pin, Action::Unpin))
            .on_key("delete", does(On::Do(Action::Delete)))
            .on_key("cmd-backspace", does(On::Do(Action::Delete)))
            .child(
                col()
                    .w(SIZE.0)
                    .h(SIZE.1)
                    .opacity(sheet.shown)
                    .child(search(clipboard))
                    .child(self.middle(app))
                    .child(foot(clipboard)),
            )
            .children(over(clipboard));
        stage.child(body).children(hung.edges(app))
    }
}

fn search(clipboard: &Clipboard) -> Node {
    let at = if clipboard.pinned_only { 1.0 } else { 0.0 };
    let option = |label: &str, only: bool| {
        let on = clipboard.pinned_only == only;
        row()
            .w(OPTION.0)
            .h(OPTION.1)
            .items_center()
            .justify_center()
            .cursor(Cursor::Pointer)
            .ax_selected(on)
            .child(
                text(label)
                    .size(12)
                    .weight(if on { 600 } else { 400 })
                    .color(if on { ON_PILL } else { DIM }),
            )
            .on_click(does(On::Pinned(only)))
    };
    let pill = stack()
        .key("clipboard-pill")
        .absolute()
        .top(3)
        .left(3.0 + at * OPTION.0)
        .w(OPTION.0)
        .h(OPTION.1)
        .rounded_full()
        .bg(PILL)
        .transition(MOVE);
    let filter = stack()
        .w(2.0 * OPTION.0 + 6.0)
        .h(OPTION.1 + 6.0)
        .shrink(0.0)
        .rounded_full()
        .bg(rgba(0xffffff14))
        .child(pill)
        .child(
            row()
                .absolute()
                .top(3)
                .left(3)
                .child(option("All", false))
                .child(option("Pinned", true)),
        );
    row()
        .h(SEARCH)
        .shrink(0.0)
        .gap(12)
        .pl(22)
        .pr(16)
        .items_center()
        .child(icon(Icon::Search, 18.0, DIM))
        .child(
            input(&clipboard.query)
                .key(FIELDS.search)
                .placeholder("Search clipboard history")
                .caret_color(INK)
                .grow()
                .size(17)
                .color(INK)
                .on_change(|this: &mut ClipboardView, e, cx| {
                    this.act(On::Type(e.text.to_owned()), cx)
                })
                .on_commit(commit),
        )
        .child(filter)
        .child(
            round(Icon::Close, 28.0, 14.0, INK)
                .label("Close")
                .on_click(does(On::Close)),
        )
}

fn commit(this: &mut ClipboardView, e: &Event, cx: &mut Cx) {
    if e.key == "enter" {
        this.act(On::Enter, cx);
    }
}

impl ClipboardView {
    fn middle(&self, app: &App) -> Node {
        let clipboard = &app.clipboard;
        let Some(entry) = clipboard.chosen() else {
            let none = match (
                clipboard.is_empty(),
                clipboard.query.is_empty(),
                clipboard.pinned_only,
            ) {
                (true, _, _) => "Nothing copied yet",
                (false, true, true) => "Nothing pinned yet",
                (false, _, _) => "Nothing matches",
            };
            let none = text(none).size(13).color(DIM);
            return col().h(LIST.1).items_center().justify_center().child(none);
        };
        row()
            .h(LIST.1)
            .shrink(0.0)
            .px(PAD)
            .gap(PAD)
            .child(self.list(app))
            .child(clip_detail::detail(entry, &self.pictures))
    }

    fn list(&self, app: &App) -> Node {
        let clipboard = &app.clipboard;
        let now = app.clock.seconds(app.now());
        let chosen = clipboard.place(clipboard.selected).map(|top| {
            stack()
                .key("copied")
                .absolute()
                .top(top)
                .left(0)
                .w(LIST.0)
                .h(ROW)
                .rounded(ROUND)
                .bg(rgba(0xffffff29))
                .transition(MOVE)
        });
        let items = clipboard.items().iter().filter_map(|(item, top)| {
            let node = match *item {
                Item::Header(section) => header(section.label()),
                Item::Row(at) => self.row(clipboard, at, now)?,
            };
            Some(node.absolute().top(*top).left(0).w(LIST.0))
        });
        stack()
            .key(FIELDS.rows)
            .w(LIST.0)
            .h(LIST.1)
            .shrink(0.0)
            .scroll_y()
            .child(
                stack()
                    .w_full()
                    .h(clipboard.tall() + PAD)
                    .child(chosen)
                    .children(items),
            )
    }

    fn row(&self, clipboard: &Clipboard, at: usize, now: u64) -> Option<Node> {
        let entry = clipboard.entry(at)?;
        let end = match clipboard.mark(entry.id) {
            Some(number) => row()
                .h(20)
                .min_w(20)
                .px(5)
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(PILL)
                .child(text(number).size(11).weight(600).color(ON_PILL)),
            None => text(short_ago(now.saturating_sub(entry.copied)))
                .size(11.5)
                .color(DIM),
        };
        let marking = move |this: &mut ClipboardView, e: &Event, cx: &mut Cx| {
            this.act(On::Point(at), cx);
            if e.mods.cmd || e.mods.ctrl {
                either(Action::Mark, Action::Unmark)(this, e, cx);
            } else if e.clicks == 2 {
                this.act(On::Enter, cx);
            }
        };
        let row = row()
            .h(ROW)
            .px(12)
            .gap(10)
            .items_center()
            .rounded(ROUND)
            .hover(|n| n.bg(rgba(0xffffff10)))
            .child(
                row()
                    .w(20)
                    .h(20)
                    .shrink(0.0)
                    .items_center()
                    .justify_center()
                    .child(self.face(entry)),
            )
            .child(
                text(title(&entry.content, entry.content.kind()))
                    .size(13)
                    .truncate()
                    .grow(),
            )
            .child(end)
            .on_click(marking)
            .on_right_click(move |this: &mut ClipboardView, _, cx| {
                this.act(On::Point(at), cx);
                this.act(On::Panel, cx);
            });
        Some(row)
    }

    /// A colour's swatch, an image's or a file's picture, or the icon of the app it came from.
    fn face(&self, entry: &Entry) -> Node {
        const SIDE: f32 = 20.0;
        let from = || entry.app.clone().map(Of::Path);
        let of = match &entry.content {
            Content::Text(value) if entry.content.kind() == Kind::Color => {
                let [r, g, b] = clip_kind::color(value.trim()).unwrap_or_default();
                let color = rgb(u32::from_be_bytes([0, r, g, b]));
                return stack()
                    .w(18)
                    .h(18)
                    .shrink(0.0)
                    .rounded(6)
                    .border(1, LIT)
                    .bg(color);
            }
            Content::Text(_) => from(),
            Content::Image { .. } => Some(Of::Image(entry.id)),
            Content::Files(files) => files.first().cloned().map(Of::Path),
        };
        match of.and_then(|of| self.pictures.of(&of)) {
            Some(pixels) => image(pixels).w(SIDE).h(SIDE).shrink(0.0).rounded(5),
            None => icon(clip_detail::glyph(entry.content.kind()), 16.0, DIM),
        }
    }
}

fn header(label: &str) -> Node {
    row().h(HEADER).px(12).pb(6).items_end().child(
        text(label.to_uppercase())
            .size(11)
            .weight(600)
            .color(rgba(0xffffff57)),
    )
}

fn foot(clipboard: &Clipboard) -> Node {
    let (count, marked) = clipboard.counts();
    let (note, paste) = match (count, marked) {
        (0, 0) => ("Clipboard".to_owned(), None),
        (_, 0) => (
            format!("{} of {count}", clipboard.selected + 1),
            Some("Paste".to_owned()),
        ),
        (_, _) => (
            format!("{marked} selected"),
            Some(format!("Paste {marked}")),
        ),
    };
    let held = clipboard.panel.is_some();
    let actions = paste.into_iter().flat_map(|paste| {
        [
            action(&paste, &["Enter"], true, false).on_click(does(On::Enter)),
            action("Actions", &["Ctrl", "K"], false, held).on_click(does(On::Panel)),
        ]
    });
    footer(text(note).size(13).color(rgba(0xffffffa6)).pl(11), actions)
}

fn over(clipboard: &Clipboard) -> Vec<Node> {
    let (Some(open), Some(entry)) = (&clipboard.panel, clipboard.chosen()) else {
        return Vec::new();
    };
    let change: Does = |this, e, cx| this.act(On::Type(e.text.to_owned()), cx);
    let actions = clipboard.actions(&open.search);
    let lines: Vec<Line> = (actions.iter())
        .map(|action| Line {
            label: action.label(),
            keys: action.keys(),
        })
        .collect();
    let search = field(FIELDS.panel, &open.search, "Search for actions")
        .on_change(change)
        .on_commit(commit);
    let point = |this: &mut ClipboardView, at, cx: &mut Cx| this.act(On::PointAction(at), cx);
    let run = |this: &mut ClipboardView, cx: &mut Cx| this.act(On::Enter, cx);
    let title = title(&entry.content, entry.content.kind());
    let away = stack()
        .absolute()
        .inset(0)
        .opaque()
        .on_click(does(On::Back));
    vec![away, panel(&title, &lines, open.lit, search, point, run)]
}
