//! Kits, after Droppy's: small self-contained features that can be switched on and off one by
//! one. Each is a type of its own implementing [`Kit`] and a line in [`CATALOG`]; the island
//! owns one of each and hands them the moments they need. Which are on, and in what order, is the
//! lineup in `model::kits`, set on the Kits page's edit mode or the settings page's Store. A
//! kit that is on and has a [`Card`] shows it as a tile on the Kits page ([`page`]);
//! nothing runs while that page is off screen, since each card books its own redraws only while
//! it is drawn.

mod ai_stats;
mod audio;
mod calendar;
mod catalog;
mod checksum;
mod cleaner;
mod emoji;
mod focus;
mod launcher;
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
mod switcher;
#[cfg(test)]
pub(crate) use stay_awake::MENU_LABELS as STAY_AWAKE_LABELS;
mod weather;

use std::any::Any;
use std::path::PathBuf;

use gpui::{AnyElement, Context, MouseDownEvent, ScrollHandle, Window, point, px};

pub(crate) use catalog::{CATALOG, Category, Entry};
pub(crate) use peek_line::PeekLine;

use crate::autostart::RegString;
use crate::icons::Icon;
use crate::{Island, config, log};
use model::glance::{Glance, Key};
use model::kit_options::Values;
use model::kits::Lineup;
use model::ledge::Item;
use model::media;
use model::spring::{Spring, SpringConfig};

/// One kit. Every method has a default, so a kit implements only the moments and the
/// surfaces it uses. It is made once, when the island starts, whether it is on or off, and lives
/// as long as the island: switching it off must leave nothing of it running.
pub(crate) trait Kit: Any {
    /// The Kits page came on screen with it on, or it was switched on while the page shows.
    fn shown(&mut self, _cx: &mut Context<Island>) {}

    /// Switched on. One that is on at launch isn't told; it waits for `shown`.
    fn switched_on(&mut self, _cx: &mut Context<Island>) {}

    /// Breve started with it on: for one that must listen before the open notch first opens.
    fn launched(&mut self, _cx: &mut Context<Island>) {}

    /// Switched off: stop its threads, timers and listeners, and forget what they found.
    fn switched_off(&mut self, _cx: &mut Context<Island>) {}

    /// The media session changed, whether the kit is on or off. `visible`: the Kits page
    /// is on screen.
    fn media(&mut self, _event: &media::Event, _visible: bool, _cx: &mut Context<Island>) {}

    /// Its options were read, at launch, or changed on its pane in the Store.
    fn configure(&mut self, _values: &Values) {}

    /// Its card on the Kits page, if it has one.
    fn card(&self) -> Option<&dyn Card> {
        None
    }

    /// A badge after the title of the player on Home, if it adds to what plays.
    fn badge(&self, _cx: &mut Context<Island>) -> Option<AnyElement> {
        None
    }

    /// A pane beside the player on Home while it has one open, as tall as the player.
    fn pane(&self) -> Option<Box<dyn Card + '_>> {
        None
    }

    /// Advance its own motion by `dt` seconds; true while it still moves.
    fn step(&mut self, _dt: f32) -> bool {
        false
    }

    /// Its line in the peek, if it has something to say at a glance.
    fn peek(&self, _cx: &mut Context<Island>) -> Option<PeekLine> {
        None
    }

    /// What it has running, as a glance's countdown: the notch keeps it while it lasts.
    fn live(&self) -> Option<Glance> {
        None
    }

    /// What it offers in the right-click menu of `items` on the ledge or in the stash.
    fn ledge_actions(&self, _items: &[Item]) -> Vec<LedgeAction> {
        Vec::new()
    }

    /// Its ledge action `action` was chosen for the files at `paths`.
    fn ledge_chosen(
        &mut self,
        _action: u8,
        _paths: Vec<PathBuf>,
        _cx: &mut Context<Island>,
    ) -> Option<Effect> {
        None
    }

    /// The lines it adds to the tray icon's menu while it is on, as things stand.
    fn menu(&self) -> Vec<MenuItem> {
        Vec::new()
    }

    /// Its menu line with `action` was chosen.
    fn chosen(&mut self, _action: u8, _cx: &mut Context<Island>) -> Option<Effect> {
        None
    }
}

/// A line a kit adds to the right-click menu of files on the ledge or in the stash.
pub(crate) struct LedgeAction {
    /// With `&` before its access key.
    pub(crate) label: &'static str,
    /// What the kit is told when it is chosen.
    pub(crate) action: u8,
}

/// A line a kit adds to the tray icon's menu.
pub(crate) struct MenuItem {
    /// With `&` before its access key, if it has one.
    pub(crate) label: &'static str,
    pub(crate) icon: Icon,
    /// What the kit is told when it is chosen.
    pub(crate) action: u8,
}

/// A kit's card on the Kits page: as tall as every card, as wide as it says.
pub(crate) trait Card {
    fn width(&self) -> f32;

    /// `visible`: the Kits page is on screen, so its redraws are worth booking.
    fn render(&self, visible: bool, cx: &mut Context<Island>) -> AnyElement;
}

/// What the island must do in turn for a change a kit made: the only ways a kit reaches
/// beyond itself.
pub(crate) enum Effect {
    /// A card took the left button: no chip is being pressed.
    Pressed,
    /// Show a passing glance.
    Glance(Key, Glance),
    /// Turn to the Kit Store on the settings page.
    OpenStore,
    /// The lineup changed, or the page went into or out of editing: the open notch springs to its
    /// new size.
    Refit,
}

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
    /// The page's strip, once it runs wider than the page shows at a time.
    scroll: ScrollHandle,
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
            scroll: ScrollHandle::new(),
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
        self.scroll.set_offset(point(px(0.0), px(0.0)));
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
        let page = self.edit.step(dt) | self.reveal.step(dt);
        (self.kits.iter_mut()).fold(page, |moving, kit| kit.step(dt) | moving)
    }

    /// The page's strip, which takes a sideways swipe until it can scroll no further.
    pub(crate) fn strip(&self) -> &ScrollHandle {
        &self.scroll
    }

    pub(crate) fn editing(&self) -> bool {
        self.editing
    }

    pub(crate) fn set_editing(&mut self, editing: bool) -> Option<Effect> {
        log(&format!("kits editing {editing}"));
        self.editing = editing;
        self.edit.set_target(if editing { FULL } else { 0.0 });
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
        assert!(state.get_mut::<focus::State>().is_some());
        assert!(state.get_mut::<audio::State>().is_some());
        assert!(state.get_mut::<stay_awake::State>().is_some());
        assert!(state.get_mut::<lyrics::State>().is_some());
        assert!(state.get_mut::<notifications::State>().is_some());
        assert!(state.get_mut::<ai_stats::State>().is_some());
        assert!(state.get_mut::<launcher::State>().is_some());
        assert!(state.get_mut::<cleaner::State>().is_some());
        assert!(state.get_mut::<spotless::State>().is_some());
        assert!(state.get_mut::<magnify::State>().is_some());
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
