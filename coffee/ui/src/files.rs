//! The ledge's page: the parked files, four to a page, under the buttons that act on them.

use std::collections::HashMap;
use std::path::PathBuf;

use breve_core::ledge::{Act as On, Shelf};
use breve_core::{Act, App, Picture};
use coffee::*;
use model::ledge::{Item, Kind, PAGE};

use crate::notch::{NotchView, does};
use crate::style::*;
use crate::{Icon, icon};

const CHIP: (f32, f32) = (104.0, 106.0);
const PITCH: f32 = CHIP.0 + 6.0;
const ROW: f32 = PAGE as f32 * PITCH;
const FRAME: f32 = 66.0;
const ICON: f32 = 54.0;
/// How far a pressed file is dragged before it comes along.
const PULL: f32 = 6.0;

/// The files' pictures as the GPU has them.
#[derive(Default)]
pub struct Pictures(HashMap<PathBuf, (Picture, Pixels)>);

impl Pictures {
    /// Keep a picture for each file that has one, and for no others.
    pub fn keep(&mut self, shelf: &Shelf) {
        let items = shelf.ledge.items();
        self.0
            .retain(|path, _| items.iter().any(|item| item.path == *path));
        for item in items {
            let Some(picture) = shelf.picture_of(&item.path) else {
                continue;
            };
            if self
                .0
                .get(&item.path)
                .is_none_or(|(kept, _)| !kept.is(picture))
            {
                let pixels = Pixels::new(picture.width, picture.height, 2.0, picture.bgra.to_vec());
                self.0.insert(item.path.clone(), (picture.clone(), pixels));
            }
        }
    }
}

pub fn files(app: &App, pictures: &Pictures, pointed: Option<usize>) -> Node {
    let shelf = &app.ledge;
    if shelf.ledge.is_empty() {
        return col()
            .size_full()
            .items_center()
            .justify_center()
            .gap(6)
            .child(icon(Icon::Download, 24.0, DIM))
            .child(text("Drop files here").size(13).color(rgba(0xffffff99)));
    }
    let along = shelf.along() * ROW;
    let chips = (shelf.ledge.items().iter().enumerate()).filter_map(|(at, item)| {
        let left = at as f32 * PITCH - along;
        // On its way, a file cut by the row's edge fades with how much of it is out of sight.
        let seen = ((left + CHIP.0).min(ROW) - left.max(0.0)).max(0.0) / CHIP.0;
        (seen > 0.0).then(|| {
            chip(shelf, pictures, at, item, pointed == Some(at))
                .left(left)
                .opacity(seen)
        })
    });
    col()
        .size_full()
        .px(10)
        .pt(10)
        .gap(6)
        .child(header(shelf))
        .child(stack().key("files").w(ROW).grow().children(chips).on_wheel(
            |this: &mut NotchView, e, cx| {
                let (dx, dy, notch) = (e.delta.x, e.delta.y, !e.precise);
                this.act(Act::Ledge(On::Scroll { dx, dy, notch }), cx);
            },
        ))
        .on_click(does(Act::Ledge(On::LetGo)))
}

fn header(shelf: &Shelf) -> Node {
    let picking = shelf.ledge.is_picking();
    let picked = !shelf.ledge.selection().is_empty();
    let has_files = shelf
        .ledge
        .picked_or_all()
        .iter()
        .any(|item| item.kind == Kind::File);
    let tool = |glyph, act, name: &str| {
        round(glyph, 28.0, 16.0, rgba(0xffffffd9))
            .label(name)
            .on_click(does(Act::Ledge(act)))
    };
    let pick =
        tool(Icon::CheckCircle, On::Pick, "Pick files").when(picking, |n| n.bg(BLUE.alpha(0.5)));
    let left = row()
        .gap(6)
        .child(pick)
        .child(picked.then(|| tool(Icon::Archive, On::Zip, "Compress")))
        .child(picked.then(|| tool(Icon::FolderExport, On::ShowInFolder, "Show in folder")));
    let right = row()
        .gap(6)
        .child(has_files.then(|| tool(Icon::Convert, On::Transform, "Transform")))
        .child(tool(Icon::Stash, On::Stash, "Move to the stash"))
        .child(tool(Icon::Delete, On::Clear, "Take off the ledge"));
    let pages = shelf.pages();
    row()
        .h(28)
        .items_center()
        .justify_between()
        .child(left)
        .child((pages > 1).then(|| {
            dots(
                "files-page",
                pages,
                shelf.page(),
                |this: &mut NotchView, at, cx| {
                    this.act(Act::Ledge(On::Page(at)), cx);
                },
            )
        }))
        .child(right)
}

fn chip(shelf: &Shelf, pictures: &Pictures, at: usize, item: &Item, pointed: bool) -> Node {
    let picked = shelf.ledge.is_selected(at);
    let picture = match pictures.0.get(&item.path) {
        Some((_, pixels)) => image(pixels).w(ICON).h(ICON).contain().rounded(6),
        None => row()
            .w(ICON - 8.0)
            .h(ICON - 8.0)
            .rounded(10)
            .bg(hue(item.badge_hue()))
            .items_center()
            .justify_center()
            .child(text(item.badge_label()).size(BODY).weight(700)),
    };
    let corner = if shelf.ledge.is_picking() {
        Some(check(picked))
    } else {
        pointed.then(|| {
            button(icon(Icon::Close, 10.0, INK))
                .absolute()
                .top(-2)
                .right(-2)
                .w(18)
                .h(18)
                .rounded_full()
                .bg(rgba(0x000000c8))
                .border(1, rgba(0xffffff2e))
                .items_center()
                .justify_center()
                .label("Take off the ledge")
                .on_click(does(Act::Ledge(On::Remove(at))))
        })
    };
    let frame = stack()
        .w(FRAME)
        .h(FRAME)
        .child(
            row()
                .key(format!("frame-{}", item.path.display()))
                .size_full()
                .rounded(14)
                .items_center()
                .justify_center()
                .bg(if picked {
                    BLUE.alpha(0.12)
                } else if pointed {
                    rgba(0xffffff12)
                } else {
                    Color::TRANSPARENT
                })
                .border(2, if picked { BLUE } else { Color::TRANSPARENT })
                .transition(Spring::SNAPPY)
                .child(picture),
        )
        .child(corner);
    col()
        .key(format!("chip-{}", item.path.display()))
        .absolute()
        .top(0)
        .w(CHIP.0)
        .h(CHIP.1)
        .pt(4)
        .items_center()
        .cursor(Cursor::Pointer)
        .label(item.name())
        .ax_selected(picked)
        .child(frame)
        .child(words(item.name()).mt(3).max_w(CHIP.0).truncate())
        .child(text(item.detail()).size(SMALL).color(INK))
        .on_hover(move |this: &mut NotchView, e, _| {
            if e.value > 0.0 {
                this.pointed = Some(at);
            } else if this.pointed == Some(at) {
                this.pointed = None;
            }
        })
        .on_click(move |this: &mut NotchView, e, cx| {
            let (ctrl, shift) = (e.mods.ctrl || e.mods.cmd, e.mods.shift);
            this.act(Act::Ledge(On::Click { at, ctrl, shift }), cx);
        })
        .on_drag(move |this: &mut NotchView, e, cx| {
            let pulled = e.delta.x.hypot(e.delta.y) >= PULL;
            if e.phase == Phase::Changed && pulled && cx.cancel_drag() {
                this.act(Act::Ledge(On::DragOut(at)), cx);
            }
        })
}

/// The corner of every file while picking: a ring, ticked once the file is picked.
fn check(picked: bool) -> Node {
    row()
        .absolute()
        .top(-3)
        .right(-3)
        .w(20)
        .h(20)
        .rounded_full()
        .items_center()
        .justify_center()
        .bg(if picked { BLUE } else { rgba(0x00000080) })
        .border(2, if picked { INK } else { rgba(0xffffffb3) })
        .child(picked.then(|| icon(Icon::Tick, 12.0, INK)))
}

/// A file type's colour: one lightness for all, so no type shouts.
fn hue(hue: f32) -> Color {
    let (s, l) = (0.55, 0.45);
    let channel = |offset: f32| {
        let k = (offset + hue * 12.0) % 12.0;
        l - s * f32::min(l, 1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    Color {
        r: channel(0.0),
        g: channel(8.0),
        b: channel(4.0),
        a: 1.0,
    }
}
