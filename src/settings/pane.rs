//! A kit's own pane in the Store: what it can be set to, as it declares in its catalog line.
//! A gear on its row opens it, sliding in over the list; the chevron goes back. A change is saved
//! at once and handed to the kit.

use gpui::{Context, Div, FontWeight, Stateful, div, prelude::*, px, rgb, rgba};

use super::controls::{FILL_HOVER, pressable, row};
use super::flip::flippable;
use super::page::{Effect, State};
use crate::icons::{Icon, icon};
use crate::kits::{CATALOG, options};
use crate::{Island, sheen};
use model::kit_options::Kind;

impl State {
    /// Open kit `at`'s pane, or with none go back to the list.
    pub(super) fn open_pane(&mut self, at: Option<usize>) -> Option<Effect> {
        match at {
            Some(at) => self.store.open(at),
            None => self.store.shown(),
        }
        Some(Effect::Redraw)
    }

    /// Set kit `at`'s option `option` to `value`, and save it.
    fn set_option(&mut self, at: usize, option: usize, value: usize) -> Option<Effect> {
        let (entry, values) = (CATALOG.get(at)?, self.options.get_mut(at)?);
        let mut changed = values.clone();
        if !changed.set(option, value) {
            return None;
        }
        if let Err(err) = options::save(entry, &changed) {
            eprintln!("breve: could not change {}'s options: {err}", entry.name);
            return None;
        }
        *values = changed.clone();
        Some(Effect::Options(at, changed))
    }

    /// The way back, and whose pane it is.
    pub(super) fn pane_header(&self, at: usize, cx: &mut Context<Island>) -> Div {
        let name = CATALOG.get(at).map_or("", |entry| entry.name);
        let back = pressable(div().id("store-back"), cx, |state| state.open_pane(None))
            .size(px(22.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .map(sheen::glass_face)
            .hover(sheen::glass_hover)
            .child(icon(Icon::ChevronLeft, 12.0, rgb(0xffffff)));
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(back)
            .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
    }

    /// Kit `at`'s options, a row each.
    pub(super) fn pane(&self, at: usize, cx: &mut Context<Island>) -> Div {
        let (Some(entry), Some(values)) = (CATALOG.get(at), self.options.get(at)) else {
            return div();
        };
        let offered = (values.options().iter().enumerate())
            .filter(|(_, opt)| options::is_offered(entry, opt.key));
        let rows = offered.map(|(option, opt)| {
            let value = values.at(option);
            match opt.kind {
                Kind::Switch { .. } => {
                    let (id, on) = (("pane-switch", option), value != 0);
                    let flip = flippable(id, on, cx, move |state| {
                        state.set_option(at, option, usize::from(!on))
                    });
                    div().child(flip.child(row(opt.label, opt.line, self.switch(id, on))))
                }
                Kind::Choice { choices, .. } => {
                    let mut segments = sheen::face(div())
                        .flex()
                        .flex_none()
                        .p(px(1.0))
                        .gap(px(2.0))
                        .rounded_full();
                    for (choice, label) in choices.iter().enumerate() {
                        let id = ("pane-choice", option * 8 + choice);
                        segments = segments.child(pressable(
                            segment(id, label, choice == value),
                            cx,
                            move |state| state.set_option(at, option, choice),
                        ));
                    }
                    row(opt.label, opt.line, segments)
                }
            }
        });
        div().flex().flex_col().children(rows)
    }
}

/// One of a choice's segments: the chosen one white.
fn segment(id: (&'static str, usize), label: &'static str, chosen: bool) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(8.0))
        .py(px(2.0))
        .rounded_full()
        .text_size(px(11.0))
        .map(|segment| match chosen {
            true => sheen::chosen(segment)
                .text_color(rgb(0x000000))
                .font_weight(FontWeight::SEMIBOLD),
            false => segment.hover(|segment| segment.bg(rgba(FILL_HOVER))),
        })
        .child(label)
}
