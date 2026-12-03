//! Droplets, after Droppy's: small self-contained features that can be switched on and off one by
//! one. Each is a type of its own implementing [`Droplet`] and a line in [`CATALOG`]; the island
//! owns one of each and hands them the moments they need. Which are on, and in what order, is the
//! lineup in `model::droplets`, set on the Widgets page's edit mode or the settings page's Store. A
//! droplet that is on and has a [`Card`] shows it as a tile on the Widgets page ([`page`]);
//! nothing runs while that page is off screen, since each card books its own redraws only while
//! it is drawn.

mod ai_stats;
mod audio;
mod calendar;
mod catalog;
mod checksum;
mod glance;
mod lyrics;
mod notifications;
pub(crate) mod options;
mod page;
mod pomodoro;
mod stats;
mod stay_awake;
mod weather;

use std::any::Any;
use std::path::PathBuf;

use gpui::{AnyElement, Context, MouseDownEvent, Window};

pub(crate) use catalog::{CATALOG, Category, Entry};
pub(crate) use glance::Glance;

use crate::autostart::RegString;
use crate::icons::Icon;
use crate::{Island, config, log};
use model::activity::{Activity, Key};
use model::droplet_options::Values;
use model::droplets::Lineup;
use model::media;
use model::shelf::Item;
use model::spring::{Spring, SpringConfig};

/// One droplet. Every method has a default, so a droplet implements only the moments and the
/// surfaces it uses. It is made once, when the island starts, whether it is on or off, and lives
/// as long as the island: switching it off must leave nothing of it running.
pub(crate) trait Droplet: Any {
    /// The Widgets page came on screen with it on, or it was switched on while the page shows.
    fn shown(&mut self, _cx: &mut Context<Island>) {}

    /// Switched on. One that is on at launch isn't told; it waits for `shown`.
    fn switched_on(&mut self, _cx: &mut Context<Island>) {}

    /// Topsy started with it on: for one that must listen before the tray first opens.
    fn launched(&mut self, _cx: &mut Context<Island>) {}

    /// Switched off: stop its threads, timers and listeners, and forget what they found.
    fn switched_off(&mut self, _cx: &mut Context<Island>) {}

    /// The media session changed, whether the droplet is on or off. `visible`: the Widgets page
    /// is on screen.
    fn media(&mut self, _event: &media::Event, _visible: bool, _cx: &mut Context<Island>) {}

    /// Its options were read, at launch, or changed on its pane in the Store.
    fn configure(&mut self, _values: &Values) {}

    /// Its card on the Widgets page, if it has one.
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
    fn peek(&self, _cx: &mut Context<Island>) -> Option<Glance> {
        None
    }

    /// What it has running, as a Live Activity's countdown: the notch keeps it while it lasts.
    fn live(&self) -> Option<Activity> {
        None
    }

    /// What it offers in the right-click menu of `items` on the shelf or in the basket.
    fn shelf_actions(&self, _items: &[Item]) -> Vec<ShelfAction> {
        Vec::new()
    }

    /// Its shelf action `action` was chosen for the files at `paths`.
    fn shelf_chosen(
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

/// A line a droplet adds to the right-click menu of files on the shelf or in the basket.
pub(crate) struct ShelfAction {
    /// With `&` before its access key.
    pub(crate) label: &'static str,
    /// What the droplet is told when it is chosen.
    pub(crate) action: u8,
}

/// A line a droplet adds to the tray icon's menu.
pub(crate) struct MenuItem {
    /// With `&` before its access key, if it has one.
    pub(crate) label: &'static str,
    pub(crate) icon: Icon,
    /// What the droplet is told when it is chosen.
    pub(crate) action: u8,
}

/// A droplet's card on the Widgets page: as tall as every card, as wide as it says.
pub(crate) trait Card {
    fn width(&self) -> f32;

    /// `visible`: the Widgets page is on screen, so its redraws are worth booking.
    fn render(&self, visible: bool, cx: &mut Context<Island>) -> AnyElement;
}

/// What the island must do in turn for a change a droplet made: the only ways a droplet reaches
/// beyond itself.
pub(crate) enum Effect {
    /// A card took the left button: no chip is being pressed.
    Pressed,
    /// Show a passing Live Activity.
    Activity(Key, Activity),
    /// Turn to the Droplet Store on the settings page.
    OpenStore,
    /// The lineup changed, or the page went into or out of editing: an open tray springs to its
    /// new size.
    Refit,
}

const SETTING: RegString<'static> = RegString::new(r"Software\topsy", "Widgets");
/// Every card's height; each has a width of its own.
pub const CARD: f32 = 104.0;

/// Every droplet, in the catalog's order, which are on, and the Widgets page's motion.
pub struct State {
    lineup: Lineup,
    droplets: Vec<Box<dyn Droplet>>,
    /// The page is being edited: tiles move, come off, and those that are off wait to go on.
    editing: bool,
    /// 0 to 100 as the page goes into editing, back as it leaves.
    edit: Spring,
    /// 0 to 100 as the page comes on screen, the tiles following it in one after another.
    reveal: Spring,
}

impl Default for State {
    fn default() -> Self {
        Self {
            lineup: match config::get().no_widgets {
                true => Lineup::new([]),
                false => saved(),
            },
            droplets: (CATALOG.iter())
                .map(|entry| {
                    let mut droplet = (entry.make)();
                    droplet.configure(&options::saved(entry));
                    droplet
                })
                .collect(),
            editing: false,
            edit: Spring::new(0.0, SpringConfig::ISLAND),
            reveal: Spring::new(FULL, REVEAL),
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
    /// The droplet of type `D`, on or off: its own tasks reach it through here.
    pub(crate) fn get_mut<D: Droplet>(&mut self) -> Option<&mut D> {
        (self.droplets.iter_mut())
            .find_map(|droplet| (droplet.as_mut() as &mut dyn Any).downcast_mut::<D>())
    }

    /// Droplet `at`'s options changed on its pane (they are saved already).
    pub(crate) fn configure(&mut self, at: usize, values: &Values) {
        if let Some(droplet) = self.droplets.get_mut(at) {
            droplet.configure(values);
        }
    }

    /// The droplets that are on, in the lineup's order.
    fn on(&self) -> impl Iterator<Item = &dyn Droplet> {
        (self.lineup.ids().iter())
            .filter_map(|id| CATALOG.iter().position(|entry| entry.id == *id))
            .map(|at| self.droplets[at].as_ref())
    }

    /// The peek's line from the first droplet in the lineup with something to say.
    pub(crate) fn peek(&self, cx: &mut Context<Island>) -> Option<Glance> {
        self.on().find_map(|droplet| droplet.peek(cx))
    }

    /// The player's badge from the first droplet in the lineup with one.
    pub(crate) fn badge(&self, cx: &mut Context<Island>) -> Option<AnyElement> {
        self.on().find_map(|droplet| droplet.badge(cx))
    }

    /// The pane beside the player, from the first droplet in the lineup with one open.
    pub(crate) fn pane(&self) -> Option<Box<dyn Card + '_>> {
        self.on().find_map(|droplet| droplet.pane())
    }

    /// The countdowns of the droplets that are on, each under its droplet's key.
    pub(crate) fn live(&self) -> Vec<(Key, Activity)> {
        (CATALOG.iter().zip(&self.droplets))
            .filter(|(entry, _)| self.lineup.contains(entry.id))
            .filter_map(|(entry, droplet)| Some((Key::Countdown(entry.id), droplet.live()?)))
            .collect()
    }

    /// What the droplets that are on offer for `items`, in the lineup's order, each with its
    /// droplet's place in the catalog.
    pub(crate) fn shelf_actions(&self, items: &[Item]) -> Vec<(usize, ShelfAction)> {
        (self.lineup.ids().iter())
            .filter_map(|id| CATALOG.iter().position(|entry| entry.id == *id))
            .flat_map(|at| {
                let actions = self.droplets[at].shelf_actions(items);
                actions.into_iter().map(move |action| (at, action))
            })
            .collect()
    }

    /// Droplet `at`'s shelf action `action` was chosen for `paths`; one switched off since is not
    /// told.
    pub(crate) fn shelf_chosen(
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
        self.droplets.get_mut(at)?.shelf_chosen(action, paths, cx)
    }

    /// The menu lines of the droplets that are on, in the lineup's order, each with its droplet's
    /// place in the catalog.
    pub(crate) fn menu(&self) -> Vec<(usize, MenuItem)> {
        (self.lineup.ids().iter())
            .filter_map(|id| CATALOG.iter().position(|entry| entry.id == *id))
            .flat_map(|at| {
                self.droplets[at]
                    .menu()
                    .into_iter()
                    .map(move |item| (at, item))
            })
            .collect()
    }

    /// Droplet `at`'s menu line with `action` was chosen; one switched off since is not told.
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
        self.droplets.get_mut(at)?.chosen(action, cx)
    }

    /// Topsy started.
    pub(crate) fn launched(&mut self, cx: &mut Context<Island>) {
        for (entry, droplet) in CATALOG.iter().zip(&mut self.droplets) {
            if self.lineup.contains(entry.id) {
                droplet.launched(cx);
            }
        }
    }

    /// The media session changed: every droplet hears it.
    pub(crate) fn media(&mut self, event: &media::Event, visible: bool, cx: &mut Context<Island>) {
        for droplet in &mut self.droplets {
            droplet.media(event, visible, cx);
        }
    }

    /// The Widgets page came on screen: the tiles come in one after another, and the droplets
    /// that are on hear it.
    pub(crate) fn shown(&mut self, cx: &mut Context<Island>) {
        self.reveal = Spring::new(0.0, REVEAL);
        self.reveal.set_target(FULL);
        for (entry, droplet) in CATALOG.iter().zip(&mut self.droplets) {
            if self.lineup.contains(entry.id) {
                droplet.shown(cx);
            }
        }
    }

    /// The Widgets page went off screen, or the tray folded: editing ends with it.
    pub(crate) fn hidden(&mut self) {
        self.editing = false;
        self.edit = Spring::new(0.0, SpringConfig::ISLAND);
    }

    /// Advance the page's springs and every droplet's motion; true while any still moves.
    pub(crate) fn step(&mut self, dt: f32) -> bool {
        let page = self.edit.step(dt) | self.reveal.step(dt);
        (self.droplets.iter_mut()).fold(page, |moving, droplet| droplet.step(dt) | moving)
    }

    fn set_editing(&mut self, editing: bool) -> Option<Effect> {
        log(&format!("widgets editing {editing}"));
        self.editing = editing;
        self.edit.set_target(if editing { FULL } else { 0.0 });
        Some(Effect::Refit)
    }

    /// Change the lineup from the page and save it. `TOPSY_NO_WIDGETS` keeps it empty and unsaved.
    fn change_lineup(
        &mut self,
        change: impl FnOnce(&mut Lineup),
        cx: &mut Context<Island>,
    ) -> Option<Effect> {
        if config::get().no_widgets {
            return None;
        }
        let mut lineup = self.lineup.clone();
        change(&mut lineup);
        if lineup == self.lineup {
            return None;
        }
        if let Err(err) = save(&lineup) {
            eprintln!("topsy: could not change the shelf widgets: {err}");
            return None;
        }
        self.set_lineup(lineup, true, cx)
    }

    /// The lineup changed (it is saved already). `visible`: the Widgets page shows, so a droplet
    /// switched on is shown at once.
    pub(crate) fn set_lineup(
        &mut self,
        lineup: Lineup,
        visible: bool,
        cx: &mut Context<Island>,
    ) -> Option<Effect> {
        if config::get().no_widgets {
            return None;
        }
        for (entry, droplet) in CATALOG.iter().zip(&mut self.droplets) {
            match (self.lineup.contains(entry.id), lineup.contains(entry.id)) {
                (true, false) => droplet.switched_off(cx),
                (false, true) => {
                    droplet.switched_on(cx);
                    if visible {
                        droplet.shown(cx);
                    }
                }
                (true, true) | (false, false) => {}
            }
        }
        self.lineup = lineup;
        Some(Effect::Refit)
    }
}

/// Every droplet's id, in the catalog's order.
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

pub fn save(lineup: &Lineup) -> windows::core::Result<()> {
    SETTING.set(&lineup.serialize())
}

/// The left button going down on a card stays there: the island under it neither starts a drag
/// nor opens. For `cx.listener`.
fn keep_press(island: &mut Island, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Island>) {
    island.update_droplets(cx, |_, _, _| Some(Effect::Pressed));
    cx.stop_propagation();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_droplet_is_found_by_its_type() {
        let mut state = State {
            lineup: Lineup::new([]),
            ..State::default()
        };
        assert!(state.get_mut::<calendar::State>().is_some());
        assert!(state.get_mut::<pomodoro::State>().is_some());
        assert!(state.get_mut::<audio::State>().is_some());
        assert!(state.get_mut::<stay_awake::State>().is_some());
        assert!(state.get_mut::<lyrics::State>().is_some());
        assert!(state.get_mut::<notifications::State>().is_some());
        assert!(state.get_mut::<ai_stats::State>().is_some());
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
