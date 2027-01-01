//! The kits: small tools that go on and off one by one, each a tile on the Kits page. What one
//! knows and does is a field of [`Kits`] and its arms below; which are on, and where, is the lineup.

use std::ops::Range;
use std::time::{Duration, Instant};

use model::calendar::{Browse, Date, Weekday};
use model::focus::{Clock, FocusTimer, Phase};
use model::glance::{Countdown, Glance, Key};
pub use model::kit_grid::GAP;
use model::kit_grid::{self, COLUMNS};
use model::kits::Lineup;
use model::pages::Pages;
use model::spring::{Spring, SpringConfig};
use model::stats::{Reading, Stats};
use model::weather::{Forecast, Problem, Weather};

use crate::{Ask, Pulse, layout, sooner};

/// Every tile's height.
pub const TILE: f32 = 104.0;
/// The room round the tiles, and under them for the page dots.
pub const PAD: f32 = 10.0;
pub const DOTS: f32 = 10.0;
/// The springs here run 0 to 100: their rest thresholds suit pixels, not shares.
const FULL: f32 = 100.0;
/// Soft enough for the tiles to be seen coming in one after another.
const REVEAL: SpringConfig = SpringConfig {
    stiffness: 200.0,
    damping: 23.0,
    mass: 1.0,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kit {
    Calendar,
    Focus,
    Stats,
    Weather,
}

impl Kit {
    pub const ALL: [Kit; 4] = [Kit::Calendar, Kit::Focus, Kit::Stats, Kit::Weather];

    /// How it is saved, as today's breve saves it.
    pub fn id(self) -> &'static str {
        match self {
            Kit::Calendar => "calendar",
            Kit::Focus => "pomodoro",
            Kit::Stats => "stats",
            Kit::Weather => "weather",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kit::Calendar => "Calendar",
            Kit::Focus => "Focus mode",
            Kit::Stats => "System stats",
            Kit::Weather => "Weather",
        }
    }

    pub fn width(self) -> f32 {
        match self {
            Kit::Calendar | Kit::Weather => 184.0,
            Kit::Focus => 176.0,
            Kit::Stats => 312.0,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Event {
    /// The day it is now, and the one the week starts on here.
    Today(Date, Weekday),
    Weather(Result<Forecast, Problem>),
    Reading(Reading),
}

#[derive(Clone, Copy, Debug)]
pub enum Act {
    /// The calendar, by this many months; or back to this one.
    Browse(i32),
    ThisMonth,
    Phase(Phase),
    PlayPause,
    Reset,
    /// The focus timer, by this many steps of five minutes.
    Minutes(i32),
    Put(Kit, bool),
    Page(usize),
    Scroll {
        dx: f32,
        dy: f32,
        notch: bool,
    },
}

pub struct Kits {
    lineup: Lineup,
    pub today: Date,
    pub first_day: Weekday,
    pub browse: Browse,
    pub focus: FocusTimer,
    pub weather: Weather,
    pub stats: Stats,
    /// When the stats are next due a reading, while they show.
    sample_at: Option<Instant>,
    reveal: Spring,
    pages: Pages,
    slide: Spring,
    news: Vec<(Key, Glance)>,
}

/// Where the tiles go: the strip's columns of them, how wide each is, and the pages of columns.
pub struct Layout {
    pub tiles: Vec<Kit>,
    pub columns: Vec<Range<usize>>,
    pub widths: Vec<f32>,
    pub pages: Vec<Range<usize>>,
    /// A page's width without its padding.
    pub wide: f32,
}

impl Default for Kits {
    fn default() -> Self {
        Self {
            lineup: Lineup::new(Kit::ALL.map(Kit::id)),
            today: Date::new(2027, 1, 1),
            first_day: Weekday::Monday,
            browse: Browse::default(),
            focus: FocusTimer::default(),
            weather: Weather::default(),
            stats: Stats::default(),
            sample_at: None,
            reveal: Spring::new(FULL, REVEAL),
            pages: Pages::default(),
            slide: Spring::new(0.0, SpringConfig::ISLAND),
            news: Vec::new(),
        }
    }
}

impl Kits {
    pub fn is_on(&self, kit: Kit) -> bool {
        self.lineup.contains(kit.id())
    }

    pub fn layout(&self) -> Layout {
        let tiles: Vec<Kit> = (self.lineup.ids().iter())
            .filter_map(|id| Kit::ALL.into_iter().find(|kit| kit.id() == *id))
            .collect();
        let spans: Vec<usize> = tiles
            .iter()
            .map(|kit| kit_grid::span(kit.width()))
            .collect();
        let columns = kit_grid::columns(&spans, COLUMNS);
        let taken = kit_grid::column_spans(&spans, &columns);
        Layout {
            tiles,
            pages: kit_grid::pages(&taken),
            wide: kit_grid::page_width(&taken),
            widths: taken.into_iter().map(kit_grid::span_width).collect(),
            columns,
        }
    }

    /// The Kits page's size.
    pub(crate) fn size(&self) -> (f32, f32) {
        let layout = self.layout();
        let Some(stack) = layout.columns.iter().map(|column| column.len()).max() else {
            return layout::OPEN;
        };
        let tall = stack as f32 * (TILE + GAP) - GAP;
        let dots = if layout.pages.len() > 1 { DOTS } else { 0.0 };
        (layout.wide + 2.0 * PAD, tall + 2.0 * PAD + dots)
    }

    /// How far tile `index` of `count` has come in, 0 to 1 and a little past it.
    pub fn entrance(&self, index: usize, count: usize) -> f32 {
        kit_grid::entrance(self.reveal.value / FULL, index, count)
    }

    pub fn page(&self) -> usize {
        self.pages.at()
    }

    /// How far the strip has moved along, in pages.
    pub fn along(&self) -> f32 {
        self.slide.value / FULL
    }

    pub(crate) fn shown(&mut self) {
        self.browse = Browse::default();
        self.reveal.value = 0.0;
        self.reveal.velocity = 0.0;
    }

    pub(crate) fn hear(&mut self, event: Event, now: Instant) {
        match event {
            Event::Today(today, first) => (self.today, self.first_day) = (today, first),
            Event::Weather(result) => self.weather.record(now, result),
            Event::Reading(reading) => self.stats.sample(reading, now),
        }
    }

    pub(crate) fn act(&mut self, act: Act, now: Instant, _asks: &mut Vec<Ask>) {
        match act {
            Act::Browse(months) => self.browse.step(months, self.today.year_month()),
            Act::ThisMonth => self.browse = Browse::default(),
            Act::Phase(phase) => self.focus.choose(phase),
            Act::PlayPause => match self.focus.clock() {
                Clock::Running { .. } => self.focus.pause(now),
                Clock::Idle | Clock::Paused { .. } => self.focus.start(now),
            },
            Act::Reset => self.focus.reset(),
            Act::Minutes(steps) => {
                self.focus.adjust(steps);
            }
            Act::Put(kit, on) => self.lineup.set(kit.id(), on),
            Act::Page(at) => self.turn(at),
            Act::Scroll { dx, dy, notch } => {
                let count = self.layout().pages.len();
                self.pages.scroll(dx, dy, notch, count, now);
                self.turn(self.pages.at());
            }
        }
    }

    fn turn(&mut self, at: usize) {
        self.pages.show(at, self.layout().pages.len());
        self.slide.set_target(self.pages.at() as f32 * FULL);
    }

    /// What runs, for the notch to keep a line about while it does.
    pub(crate) fn live(&self) -> Vec<(Key, Glance)> {
        let Clock::Running { ends } = self.focus.clock() else {
            return Vec::new();
        };
        let what = match self.focus.phase() {
            Phase::Focus => Countdown::Focus,
            Phase::Break => Countdown::Break,
        };
        let ends = Some(ends);
        vec![(
            Key::Countdown(Kit::Focus.id()),
            Glance::Countdown { what, ends },
        )]
    }

    /// What has just happened, for the notch to say once.
    pub(crate) fn news(&mut self) -> Vec<(Key, Glance)> {
        std::mem::take(&mut self.news)
    }

    /// `shown`: the Kits page is on screen. Off it, only what runs is waited for.
    pub(crate) fn tick(
        &mut self,
        now: Instant,
        dt: f32,
        shown: bool,
        asks: &mut Vec<Ask>,
    ) -> Pulse {
        if let Some(ended) = self.focus.finish(now) {
            asks.push(Ask::Chime);
            self.news.push((Key::Timer, Glance::PhaseOver { ended }));
        }
        let second = self.focus.until_next_second(now).filter(|_| shown);
        let ends = match self.focus.clock() {
            Clock::Running { ends } => Some(ends),
            Clock::Idle | Clock::Paused { .. } => None,
        };
        if !(shown && self.is_on(Kit::Stats)) {
            self.sample_at = None;
        } else if self.sample_at.is_none_or(|at| at <= now) {
            asks.push(Ask::Sample);
            self.sample_at = Some(now + Duration::from_secs(1));
        }
        self.reveal.set_target(FULL);
        let moving = self.reveal.step(dt) | self.slide.step(dt);
        let next = sooner(ends, second.map(|left| now + left));
        Pulse::new(moving && shown, sooner(next, self.sample_at))
    }
}
