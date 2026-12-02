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
mod lyrics;
mod notifications;
mod page;
mod pomodoro;
mod stats;
mod stay_awake;
mod weather;

use std::any::Any;

use gpui::{AnyElement, Context, MouseDownEvent, Window};

use crate::autostart::RegString;
use crate::icons::Icon;
use crate::{Island, config, log};
use model::activity::{Activity, Key};
use model::droplets::Lineup;
use model::media;
use model::spring::{Spring, SpringConfig};

/// Every droplet topsy has, in the order a new lineup offers them and the Store lists them.
/// Weather is off at first, since finding where you are asks Windows for your location; Audio and
/// Stay Awake too, three tiles fill a row; and Lyrics, Notifications and AI stats wait to be asked
/// for.
pub(crate) const CATALOG: [Entry; 9] = [
    Entry::new::<calendar::State>("calendar", "Calendar", true).about(
        Category::Focus,
        Icon::Calendar,
        "Today and the month at a glance",
        "Today's date and its week number over a grid of the month, with today circled. The \
         arrows browse other months; click today to come back.",
        None,
    ),
    Entry::new::<pomodoro::State>("pomodoro", "Pomodoro", true).about(
        Category::Focus,
        Icon::Timer,
        "Focus and break timer",
        "Switch between Focus and Break, set the minutes, and start. The end of a phase chimes \
         and passes through the notch, even with the tray folded away.",
        None,
    ),
    Entry::new::<stats::State>("stats", "System stats", true).about(
        Category::System,
        Icon::Cpu,
        "CPU and memory, live",
        "CPU and memory as ring gauges, each with a rolling graph. Sampled once a second, only \
         while you are looking at it.",
        None,
    ),
    Entry::new::<weather::State>("weather", "Weather", false).about(
        Category::Glance,
        Icon::SunCloud,
        "The forecast where you are",
        "The temperature now, today's high and low, and the next hours, from Open-Meteo. It asks \
         only while the Widgets page is up and a new forecast is due.",
        Some("Your location, from Windows"),
    ),
    Entry::new::<audio::State>("audio", "Audio", false).about(
        Category::Media,
        Icon::VolumeHigh,
        "A volume slider for every app",
        "Every app playing sound, with its own level and a mute button, after Windows' volume \
         mixer.",
        None,
    ),
    Entry::new::<stay_awake::State>("awake", "Stay Awake", false).about(
        Category::System,
        Icon::Coffee,
        "Keep the PC from sleeping",
        "Keeps the PC and its screen awake, for as long as you choose or until you stop it. \
         Quitting topsy lets it sleep again.",
        None,
    ),
    Entry::new::<lyrics::State>("lyrics", "Lyrics", false).about(
        Category::Media,
        Icon::Music,
        "Sing along to what is playing",
        "The line being sung, with the one before and the one after, in time with the song. \
         Lyrics come from LRCLIB.",
        Some("Sends the song's title and artist to LRCLIB"),
    ),
    Entry::new::<notifications::State>("notifications", "Notifications", false).about(
        Category::Glance,
        Icon::Bell,
        "Your notifications, in the notch",
        "What is in the notification center, newest first: click one to open its app, or clear \
         them. A new one passes through the notch, unless Windows would hold its banner back.",
        Some("Access to your notifications, which Windows asks for once"),
    ),
    Entry::new::<ai_stats::State>("aistats", "AI stats", false).about(
        Category::Focus,
        Icon::Sparkles,
        "A receipt of your coding agents",
        "Your time with Claude Code and Codex, the tokens they used, what Claude's would have \
         cost at API prices, and your streak. Click it for the last 7 days, the last 30, then \
         Codex's plan limits.",
        Some("Reads Claude Code's and Codex's transcripts on this PC"),
    ),
];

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

    /// Its card on the Widgets page, if it has one.
    fn card(&self) -> Option<&dyn Card> {
        None
    }
}

/// A droplet's card on the Widgets page: as tall as every card, as wide as it says.
pub(crate) trait Card {
    fn width(&self) -> f32;

    /// `visible`: the Widgets page is on screen, so its redraws are worth booking.
    fn render(&self, visible: bool, cx: &mut Context<Island>) -> AnyElement;
}

/// A droplet as the catalog lists it, and as the Store shows it.
pub(crate) struct Entry {
    /// Its name in the saved lineup: a lowercase word, never changed once shipped.
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) category: Category,
    pub(crate) icon: Icon,
    /// One line under its name in the Store's list.
    pub(crate) tagline: &'static str,
    /// What it does, on its page in the Store.
    pub(crate) description: &'static str,
    /// What it reaches beyond topsy for, if anything: said before it is switched on.
    pub(crate) needs: Option<&'static str>,
    on_at_first: bool,
    make: fn() -> Box<dyn Droplet>,
}

impl Entry {
    const fn new<D: Droplet + Default>(id: &'static str, name: &'static str, on: bool) -> Self {
        Entry {
            id,
            name,
            category: Category::Glance,
            icon: Icon::Widgets,
            tagline: "",
            description: "",
            needs: None,
            on_at_first: on,
            make: make::<D>,
        }
    }

    const fn about(
        self,
        category: Category,
        icon: Icon,
        tagline: &'static str,
        description: &'static str,
        needs: Option<&'static str>,
    ) -> Self {
        Entry {
            category,
            icon,
            tagline,
            description,
            needs,
            ..self
        }
    }
}

/// The Store's shelves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Category {
    Focus,
    Glance,
    Media,
    System,
}

impl Category {
    pub(crate) const ALL: [Category; 4] = [
        Category::Focus,
        Category::Glance,
        Category::Media,
        Category::System,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Category::Focus => "Focus",
            Category::Glance => "At a glance",
            Category::Media => "Media",
            Category::System => "System",
        }
    }
}

fn make<D: Droplet + Default>() -> Box<dyn Droplet> {
    Box::new(D::default())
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
            droplets: CATALOG.iter().map(|entry| (entry.make)()).collect(),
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

    /// Advance the page's springs; true while either still moves.
    pub(crate) fn step(&mut self, dt: f32) -> bool {
        self.edit.step(dt) | self.reveal.step(dt)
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

/// The catalog's entry for `id`.
pub(crate) fn entry(id: &str) -> Option<&'static Entry> {
    CATALOG.iter().find(|entry| entry.id == id)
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
                !entry.tagline.is_empty() && !entry.description.is_empty(),
                "{} needs `about` for its place in the Store",
                entry.id
            );
        }
    }
}
