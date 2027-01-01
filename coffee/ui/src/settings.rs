//! The settings page: its sections down the side, and the switches of the one that is up.

use breve_core::kits::{Act as KitAct, Kit};
use breve_core::settings::{Section, Setting};
use breve_core::{Act, App};
use coffee::*;

use crate::notch::does;
use crate::style::*;

const SIDE: f32 = 112.0;
const ITEM: f32 = 28.0;

pub fn settings(app: &App) -> Node {
    let up = app.settings.section;
    let at = Section::ALL
        .iter()
        .position(|section| *section == up)
        .unwrap_or(0);
    let sections = Section::ALL.map(|section| {
        row()
            .h(ITEM)
            .px(10)
            .items_center()
            .rounded(10)
            .cursor(Cursor::Pointer)
            .ax_selected(section == up)
            .child(words(section.name()))
            .on_click(does(Act::Section(section)))
    });
    let side = stack()
        .w(SIDE)
        .child(
            stack()
                .key("section-light")
                .absolute()
                .top(at as f32 * ITEM)
                .w(SIDE)
                .h(ITEM)
                .rounded(10)
                .bg(FACE)
                .transition(MOVE),
        )
        .child(col().w(SIDE).children(sections));
    let switches = (Setting::ALL.iter().copied())
        .filter(|setting| setting.section() == up)
        .map(|setting| {
            let on = app.settings.is_on(setting);
            line(
                setting.id(),
                setting.label(),
                setting.line(),
                on,
                Act::Set(setting, !on),
            )
        });
    let kits = Kit::ALL
        .into_iter()
        .filter(|_| up == Section::Kits)
        .map(|kit| {
            let on = app.kits.is_on(kit);
            line(
                kit.id(),
                kit.name(),
                about(kit),
                on,
                Act::Kit(KitAct::Put(kit, !on)),
            )
        });
    row().size_full().p(16).gap(16).child(side).child(
        col()
            .key(format!("section-{}", up.name()))
            .grow()
            .h_full()
            .scroll_y()
            .gap(2)
            .children(switches)
            .children(kits),
    )
}

fn about(kit: Kit) -> &'static str {
    match kit {
        Kit::Calendar => "Today, its week, and the month to browse",
        Kit::Focus => "A focus and break timer that chimes at the end",
        Kit::Stats => "Memory, disk, processor and network",
        Kit::Weather => "Now and the next hours, where you are",
    }
}

/// A switch with its name and what it does. All of it can be clicked.
fn line(id: &str, name: &str, what: &str, on: bool, act: Act) -> Node {
    row()
        .px(10)
        .py(7)
        .gap(12)
        .items_center()
        .rounded(10)
        .cursor(Cursor::Pointer)
        .hover(|n| n.bg(rgba(0xffffff12)))
        .child(
            col()
                .grow()
                .gap(1)
                .child(text(name).size(13).weight(600))
                .child(text(what).size(11).color(rgba(0xffffffcc)).truncate()),
        )
        .child(toggle(id, on))
        .on_click(does(act))
}
