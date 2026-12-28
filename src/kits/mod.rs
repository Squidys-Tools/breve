//! Kits, after Droppy's: small self-contained features that can be switched on and off one by
//! one. Each is a type of its own implementing [`Kit`] and a line in [`CATALOG`]; the island
//! owns one of each and hands them the moments they need. Which are on, and in what order, is the
//! lineup in `model::kits`, set on the Kits page's edit mode or the settings page's Store. A
//! kit that is on and has a [`Card`] shows it as a tile on the Kits page ([`page`]);
//! nothing runs while that page is off screen, since each card books its own redraws only while
//! it is drawn.

mod ai_stats;
mod arrange;
mod audio;
mod calendar;
pub(crate) mod camera;
mod catalog;
mod checksum;
mod cleaner;
pub(crate) mod copy_text;
pub(crate) mod cutout;
mod emoji;
mod focus;
mod kit;
mod lyrics;
pub(crate) mod magnify;
mod notifications;
pub(crate) mod options;
mod page;
mod panel;
mod peek_line;
pub(crate) mod spotless;
mod stats;
mod stay_awake;
mod strip;
mod switcher;
#[cfg(test)]
pub(crate) use stay_awake::MENU_LABELS as STAY_AWAKE_LABELS;
mod weather;

use std::any::Any;
use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    AnyElement, ClickEvent, Context, Div, MouseButton, MouseDownEvent, Stateful, Window, prelude::*,
};

pub(crate) use catalog::{CATALOG, Category, Entry};
pub(crate) use kit::{Card, Effect, Kit, LedgeAction, MenuItem, Stage};
pub(crate) use peek_line::PeekLine;

use crate::autostart::RegString;
use crate::booking::Booking;
use crate::{Island, config, log};
use model::glance::{Glance, Key};
use model::kit_grid::Pages;
use model::kit_options::Values;
use model::kits::Lineup;
use model::ledge::Item;
use model::media;
use model::spring::{Spring, SpringConfig};

/// Saved under the kits' first name.
const SETTING: RegString<'static> = RegString::new(r"Software\breve", "Widgets");
/// Every card's height; each has a width of its own.
pub const CARD: f32 = 104.0;

/// Every kit, in the catalog's order, which are on, and the Kits page's motion.
pub struct State {
    lineup: Lineup,
    kits: Vec<Box<dyn Kit>>,
    /// The page is being edited: tiles move, come off, and those that are off wait to go on.
    editing: bool,
    /// 0 to 100 as the page goes into editing, back as it leaves.
    edit: Spring,
    /// 0 to 100 as the page comes on screen, the tiles following it in one after another.
    reveal: Spring,
    /// Which page of the strip shows, past four tiles.
    pages: Pages,
    /// The strip's place, in pages times [`FULL`], springing to the page that shows.
    slide: Spring,
}

impl Default for State {
    fn default() -> Self {
        Self {
            lineup: match config::get().no_kits {
                true => Lineup::new([]),
                false => saved(),
            },
            kits: (CATALOG.iter())
                .map(|entry| {
                    let mut kit = (entry.make)();
                    kit.configure(&options::saved(entry));
                    kit
                })
                .collect(),
            editing: false,
            edit: Spring::new(0.0, SpringConfig::ISLAND),
            reveal: Spring::new(FULL, REVEAL),
            pages: Pages::default(),
            slide: Spring::new(0.0, SpringConfig::ISLAND),
        }
    }
}

/// Where the page's springs rest when it is all the way in.
const FULL: f32 = 100.0;
/// Softer than the island's, so the tiles' stagger reads.
const REVEAL: SpringConfig = SpringConfig {
    stiffness: 200.0,
    damping: 23.0,
    mass: 1.0,
};

impl State {
    /// The kit of type `D`, on or off: its own tasks reach it through here.
    pub(crate) fn get_mut<D: Kit>(&mut self) -> Option<&mut D> {
        (self.kits.iter_mut()).find_map(|kit| (kit.as_mut() as &mut dyn Any).downcast_mut::<D>())
    }

    /// Kit `at`'s options changed on its pane (they are saved already).
    pub(crate) fn configure(&mut self, at: usize, values: &Values) {
        if let Some(kit) = self.kits.get_mut(at) {
            kit.configure(values);
        }
    }

    /// Whether kit `id` is on.
    pub(crate) fn is_on(&self, id: &str) -> bool {
        self.lineup.contains(id)
    }

    /// The kits that are on, in the lineup's order.
    fn on(&self) -> impl Iterator<Item = &dyn Kit> {
        (self.lineup.ids().iter())
            .filter_map(|id| CATALOG.iter().position(|entry| entry.id == *id))
            .map(|at| self.kits[at].as_ref())
    }

    /// The peek's line from the first kit in the lineup with something to say.
    pub(crate) fn peek(&self, cx: &mut Context<Island>) -> Option<PeekLine> {
        self.on().find_map(|kit| kit.peek(cx))
    }

    /// The player's badge from the first kit in the lineup with one.
    pub(crate) fn badge(&self, cx: &mut Context<Island>) -> Option<AnyElement> {
        self.on().find_map(|kit| kit.badge(cx))
    }

    /// The pane beside the player, from the first kit in the lineup with one open.
    pub(crate) fn pane(&self) -> Option<Box<dyn Card + '_>> {
        self.on().find_map(|kit| kit.pane())
    }

    /// The stage over the Kits page, from the first kit in the lineup with one up.
    pub(crate) fn stage(&self) -> Option<&dyn Stage> {
        self.on().find_map(|kit| kit.stage())
    }

    /// Put away whatever stage is up.
    pub(crate) fn unstage(&mut self, cx: &mut Context<Island>) -> Option<Effect> {
        (CATALOG.iter().zip(&mut self.kits))
            .filter(|(entry, _)| self.lineup.contains(entry.id))
            .fold(None, |effect, (_, kit)| kit.unstage(cx).or(effect))
    }

    /// The countdowns of the kits that are on, each under its kit's key.
    pub(crate) fn live(&self) -> Vec<(Key, Glance)> {
        (CATALOG.iter().zip(&self.kits))
            .filter(|(entry, _)| self.lineup.contains(entry.id))
            .filter_map(|(entry, kit)| Some((Key::Countdown(entry.id), kit.live()?)))
            .collect()
    }

    /// What the kits that are on offer for `items`, in the lineup's order, each with its
    /// kit's place in the catalog.
    pub(crate) fn ledge_actions(&self, items: &[Item]) -> Vec<(usize, LedgeAction)> {
        (self.lineup.ids().iter())
            .filter_map(|id| CATALOG.iter().position(|entry| entry.id == *id))
            .flat_map(|at| {
                let actions = self.kits[at].ledge_actions(items);
                actions.into_iter().map(move |action| (at, action))
            })
            .collect()
    }

    /// Kit `at`'s ledge action `action` was chosen for `paths`; one switched off since is not
    /// told.
    pub(crate) fn ledge_chosen(
        &mut self,
        at: usize,
        action: u8,
        paths: Vec<PathBuf>,
        cx: &mut Context<Island>,
    ) -> Option<Effect> {
        let entry = CATALOG.get(at)?;
        if !self.lineup.contains(entry.id) {
            return None;
        }
        self.kits.get_mut(at)?.ledge_chosen(action, paths, cx)
    }

    /// The menu lines of the kits that are on, in the lineup's order, each with its kit's
    /// place in the catalog.
    pub(crate) fn menu(&self) -> Vec<(usize, MenuItem)> {
        (self.lineup.ids().iter())
            .filter_map(|id| CATALOG.iter().position(|entry| entry.id == *id))
            .flat_map(|at| self.kits[at].menu().into_iter().map(move |item| (at, item)))
            .collect()
    }

    /// Kit `at`'s menu line with `action` was chosen; one switched off since is not told.
    pub(crate) fn chosen(
        &mut self,
        at: usize,
        action: u8,
        cx: &mut Context<Island>,
    ) -> Option<Effect> {
        let entry = CATALOG.get(at)?;
        if !self.lineup.contains(entry.id) {
            return None;
        }
        self.kits.get_mut(at)?.chosen(action, cx)
    }

    /// Breve started.
    pub(crate) fn launched(&mut self, cx: &mut Context<Island>) {
        for (entry, kit) in CATALOG.iter().zip(&mut self.kits) {
            if self.lineup.contains(entry.id) {
                kit.launched(cx);
            }
        }
    }

    /// The media session changed: every kit hears it.
    pub(crate) fn media(&mut self, event: &media::Event, visible: bool, cx: &mut Context<Island>) {
        for kit in &mut self.kits {
            kit.media(event, visible, cx);
        }
    }

    /// The Kits page came on screen: the tiles come in one after another, and the kits
    /// that are on hear it.
    pub(crate) fn shown(&mut self, cx: &mut Context<Island>) {
        self.reveal = Spring::new(0.0, REVEAL);
        self.reveal.set_target(FULL);
        self.pages = Pages::default();
        self.slide = Spring::new(0.0, SpringConfig::ISLAND);
        for (entry, kit) in CATALOG.iter().zip(&mut self.kits) {
            if self.lineup.contains(entry.id) {
                kit.shown(cx);
            }
        }
    }

    /// The Kits page went off screen, or the open notch folded: editing ends with it.
    pub(crate) fn hidden(&mut self) {
        self.editing = false;
        self.edit = Spring::new(0.0, SpringConfig::ISLAND);
    }

    /// Advance the page's springs and every kit's motion; true while any still moves.
    pub(crate) fn step(&mut self, dt: f32) -> bool {
        let page = self.edit.step(dt) | self.reveal.step(dt) | self.slide.step(dt);
        (self.kits.iter_mut()).fold(page, |moving, kit| kit.step(dt) | moving)
    }

    pub(crate) fn editing(&self) -> bool {
        self.editing
    }

    pub(crate) fn set_editing(&mut self, editing: bool) -> Option<Effect> {
        log(&format!("kits editing {editing}"));
        self.editing = editing;
        self.edit.set_target(if editing { FULL } else { 0.0 });
        self.turn(self.pages.at());
        Some(Effect::Refit)
    }

    /// Change the lineup from the page and save it. `BREVE_NO_KITS` keeps it empty and unsaved.
    fn change_lineup(
        &mut self,
        change: impl FnOnce(&mut Lineup),
        cx: &mut Context<Island>,
    ) -> Option<Effect> {
        if config::get().no_kits {
            return None;
        }
        let mut lineup = self.lineup.clone();
        change(&mut lineup);
        if lineup == self.lineup {
            return None;
        }
        if let Err(err) = save(&lineup) {
            eprintln!("breve: could not change the kits: {err}");
            return None;
        }
        self.set_lineup(lineup, true, cx)
    }

    /// The lineup changed (it is saved already). `visible`: the Kits page shows, so a kit
    /// switched on is shown at once.
    pub(crate) fn set_lineup(
        &mut self,
        lineup: Lineup,
        visible: bool,
        cx: &mut Context<Island>,
    ) -> Option<Effect> {
        if config::get().no_kits {
            return None;
        }
        for (entry, kit) in CATALOG.iter().zip(&mut self.kits) {
            match (self.lineup.contains(entry.id), lineup.contains(entry.id)) {
                (true, false) => kit.switched_off(cx),
                (false, true) => {
                    kit.switched_on(cx);
                    if visible {
                        kit.shown(cx);
                    }
                }
                (true, true) | (false, false) => {}
            }
        }
        self.lineup = lineup;
        self.turn(self.pages.at());
        // A kit's command answers its shortcut only while the kit is on.
        cx.defer(|cx| crate::launcher::shortcuts::arm(cx));
        Some(Effect::Refit)
    }
}

/// Every kit's id, in the catalog's order.
pub(crate) fn ids() -> [&'static str; CATALOG.len()] {
    CATALOG.map(|entry| entry.id)
}

/// The lineup as saved, or the first one if it never was.
pub fn saved() -> Lineup {
    match SETTING.value() {
        Some(saved) => Lineup::parse(&saved, &ids()),
        None => Lineup::new(
            (CATALOG.iter())
                .filter(|entry| entry.on_at_first)
                .map(|entry| entry.id),
        ),
    }
}

pub fn save(lineup: &Lineup) -> crate::os::Result<()> {
    SETTING.set(&lineup.serialize())
}

/// The left button going down on a card stays there: the island under it neither starts a drag
/// nor opens. For `cx.listener`.
fn keep_press(island: &mut Island, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Island>) {
    island.update_kits(cx, |_, _, _| Some(Effect::Pressed));
    cx.stop_propagation();
}

/// Make `element` a button that hands `press` to kit `K` through `apply`. The press stays inside
/// the card: the island under it neither starts a drag nor opens.
fn pressable<K: Kit, P: Copy + 'static>(
    element: Stateful<Div>,
    press: P,
    cx: &mut Context<Island>,
    apply: fn(&mut K, P, &mut Context<Island>),
) -> Stateful<Div> {
    element
        .cursor_pointer()
        .hover(|style| style.opacity(0.8))
        .active(|style| style.opacity(0.6))
        .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
        .on_click(cx.listener(move |island, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
            island.update_kit(cx, |kit: &mut K, _, cx| {
                apply(kit, press, cx);
                None
            });
        }))
}

/// Redraw the kits after `after`, if they are still drawn: a countdown reading its next second.
fn redraw_after(ticking: &Booking, after: Duration, cx: &mut Context<Island>) {
    ticking.book(after, cx, |island, cx| {
        island.update_kits(cx, |_, visible, cx| {
            if visible {
                cx.notify();
            }
            None
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kit_is_found_by_its_type() {
        let mut state = State {
            lineup: Lineup::new([]),
            ..State::default()
        };
        assert!(state.get_mut::<calendar::State>().is_some());
        assert!(state.get_mut::<camera::State>().is_some());
        assert!(state.get_mut::<focus::State>().is_some());
        assert!(state.get_mut::<audio::State>().is_some());
        assert!(state.get_mut::<stay_awake::State>().is_some());
        assert!(state.get_mut::<lyrics::State>().is_some());
        assert!(state.get_mut::<notifications::State>().is_some());
        assert!(state.get_mut::<ai_stats::State>().is_some());
        assert!(state.get_mut::<cleaner::State>().is_some());
        assert!(state.get_mut::<spotless::State>().is_some());
        assert!(state.get_mut::<magnify::State>().is_some());
        assert!(state.get_mut::<copy_text::State>().is_some());
    }

    #[test]
    fn catalog_ids_are_distinct_lowercase_words() {
        for (at, entry) in CATALOG.iter().enumerate() {
            assert!(
                !entry.id.is_empty() && entry.id.bytes().all(|b| b.is_ascii_lowercase()),
                "{}: a saved lineup splits on commas and trims spaces",
                entry.id
            );
            assert!(
                CATALOG[..at].iter().all(|before| before.id != entry.id),
                "{} is listed twice",
                entry.id
            );
            assert!(
                !entry.line.is_empty(),
                "{} needs `about` for its place in the Store",
                entry.id
            );
        }
    }
}
