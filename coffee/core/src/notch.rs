//! The notch's shape and how it moves: hidden above the top edge, dropped a line down, or open on a
//! page. It knows nothing of what it shows but the size that takes.
//!
//! What it *is* ([`Mode`]) changes at once; what is *on screen* ([`Notch::on_screen`]) follows, since
//! a closed notch keeps what it shows until it has slid out through the edge.

use std::time::{Duration, Instant};

use model::notch::{page_shown, peek_shown};
use model::open_cause::OpenCause;
use model::pager::{Page, Step, Swipe};
use model::slide::{self, Slide};
use model::spring::{Spring, SpringConfig, stretched};

use crate::{Pulse, layout, sooner};

/// How long the pointer rests on the edge before the notch comes down.
const REVEAL: Duration = Duration::from_millis(150);
/// How long a line stays once the pointer has left it, and an open notch.
const LINGER: Duration = Duration::from_millis(400);
const LEAVE: Duration = Duration::from_millis(1500);
/// How far a new page slides in from the side it lies on.
const TURN: f32 = 42.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Hidden,
    /// One line: what plays, a volume change, a running download.
    Drop,
    Open,
}

/// The notch as it is drawn this frame.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub width: f32,
    pub height: f32,
    /// How far up through the top edge it has slid.
    pub lift: f32,
    /// How far the page switch has come out under it.
    pub strip: f32,
    /// The height it is on its way to, which its black is measured on.
    pub reach: f32,
    /// How much of the open page, or of the line, shows: 0 to 1.
    pub page: f32,
    pub line: f32,
    /// How far the page still is from its place after a turn.
    pub turn: f32,
}

/// On its way out through the edge, or caught and on its way back.
struct Leaving {
    slide: Slide,
    from: Mode,
    /// How much of its page or line showed as it left.
    shown: f32,
    reach: f32,
}

pub struct Notch {
    mode: Mode,
    cause: OpenCause,
    page: Page,
    width: Spring,
    height: Spring,
    strip: Spring,
    turn: Spring,
    swipe: Swipe,
    leaving: Option<Leaving>,
    /// The size of the page that is up, and of the line there is to show, if there is one.
    page_size: (f32, f32),
    line_size: Option<(f32, f32)>,
    /// The pointer is over it, or holds something of its.
    over: bool,
    held: bool,
    reveal_at: Option<Instant>,
    fold_at: Option<Instant>,
}

impl Default for Notch {
    fn default() -> Self {
        let still = |value| Spring::new(value, SpringConfig::ISLAND);
        Self {
            mode: Mode::Hidden,
            cause: OpenCause::Opened,
            page: Page::Home,
            width: still(layout::DROP.0),
            height: still(0.0),
            strip: still(0.0),
            turn: still(0.0),
            swipe: Swipe::default(),
            leaving: None,
            page_size: layout::OPEN,
            line_size: None,
            over: false,
            held: false,
            reveal_at: None,
            fold_at: None,
        }
    }
}

impl Notch {
    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn page(&self) -> Page {
        self.page
    }

    /// What is on screen: the mode, or what the notch still shows while it leaves.
    pub fn on_screen(&self) -> Mode {
        match &self.leaving {
            Some(leaving) if !leaving.slide.is_returning() => leaving.from,
            Some(_) | None => self.mode,
        }
    }

    pub(crate) fn edge(&mut self, at: bool, now: Instant) {
        self.reveal_at = (at && self.mode == Mode::Hidden).then_some(now + REVEAL);
    }

    pub(crate) fn over(&mut self, over: bool, now: Instant) {
        self.over = over;
        self.fold_at = match (over, self.mode) {
            (true, _) | (_, Mode::Hidden) => None,
            (false, Mode::Drop) => Some(now + LINGER),
            (false, Mode::Open) => Some(now + LEAVE),
        };
    }

    /// Something of the notch's is held: it stays wherever the pointer goes.
    pub(crate) fn hold(&mut self, held: bool) {
        self.held = held;
    }

    pub(crate) fn open(&mut self, cause: OpenCause, now: Instant) {
        let caught = self.on_screen() == Mode::Open && self.page == cause.page();
        if self.mode == Mode::Open {
            if cause != OpenCause::Opened {
                self.turn(cause.page());
            }
        } else if !caught {
            self.page = cause.page();
            self.turn = Spring::new(0.0, SpringConfig::ISLAND);
        }
        self.cause = cause;
        self.fold_at = (cause.folds_after())
            .filter(|_| !self.over)
            .map(|after| now + after);
        self.go(Mode::Open);
    }

    pub(crate) fn fold(&mut self, _now: Instant) {
        self.fold_at = None;
        self.over = false;
        self.go(self.rest());
    }

    /// The drag it opened for went elsewhere, or can't land.
    pub(crate) fn drag_gone(&mut self, now: Instant) {
        if self.mode == Mode::Open && self.cause.closed_by_refusal() {
            self.fold(now);
        }
    }

    /// Turn to `page`; false if it is up already.
    pub(crate) fn turn(&mut self, page: Page) -> bool {
        if page == self.page {
            return false;
        }
        let way = if page.index() > self.page.index() {
            1.0
        } else {
            -1.0
        };
        self.turn.value = way * TURN;
        self.turn.velocity = 0.0;
        self.page = page;
        true
    }

    pub(crate) fn swipe(&mut self, dx: f32, dy: f32, now: Instant) -> Option<Step> {
        (self.swipe.scroll(dx, dy, now)).filter(|_| self.mode == Mode::Open)
    }

    /// The sizes of the open page and of the line there is to show, if there is one.
    pub(crate) fn fit(&mut self, page: (f32, f32), line: Option<(f32, f32)>) {
        self.page_size = page;
        self.line_size = line;
    }

    /// What it folds to: a line that has something to say stays.
    fn rest(&self) -> Mode {
        match self.line_size {
            Some(_) => Mode::Drop,
            None => Mode::Hidden,
        }
    }

    fn go(&mut self, to: Mode) {
        let seen = self.on_screen();
        let leaving = self.is_leaving();
        let look = self.look();
        self.mode = to;
        let motion = match (seen, to) {
            (_, Mode::Open) => SpringConfig::OPEN,
            (Mode::Open, Mode::Drop) => SpringConfig::FOLD,
            (_, Mode::Hidden | Mode::Drop) => SpringConfig::ISLAND,
        };
        match (seen, to) {
            (Mode::Hidden, _) => self.move_with(motion),
            (Mode::Drop | Mode::Open, Mode::Hidden) if leaving => {}
            (Mode::Drop | Mode::Open, Mode::Hidden) => self.leave(seen, look),
            // A line that comes along as the open notch leaves drops down after it.
            (Mode::Open, Mode::Drop) if leaving => {}
            (Mode::Drop | Mode::Open, Mode::Drop | Mode::Open) => {
                if let Some(leaving) = &mut self.leaving {
                    leaving.slide.come_back();
                }
                self.move_with(motion);
            }
        }
    }

    fn move_with(&mut self, motion: SpringConfig) {
        self.width.set_config(motion);
        self.height.set_config(motion);
    }

    fn is_leaving(&self) -> bool {
        (self.leaving.as_ref()).is_some_and(|leaving| !leaving.slide.is_returning())
    }

    fn leave(&mut self, from: Mode, look: Look) {
        let height = self.height.value;
        let seconds = slide::duration(height);
        let shown = match from {
            Mode::Open => look.page,
            Mode::Drop => look.line,
            Mode::Hidden => 0.0,
        };
        let slide = match self.leaving.take() {
            Some(mut caught) => {
                caught.slide.leave_again(height, seconds);
                caught.slide
            }
            None => Slide::leaving(height, seconds),
        };
        self.leaving = Some(Leaving {
            slide,
            from,
            shown,
            reach: self.height.target.max(height),
        });
        self.move_with(SpringConfig::FOLD);
    }

    /// The mode that follows from what has happened, and not from a press.
    fn settle(&mut self, now: Instant) {
        if self.reveal_at.is_some_and(|at| at <= now) {
            self.reveal_at = None;
            self.over = true;
            self.go(Mode::Drop);
        }
        let kept = self.over || self.held || self.fold_at.is_some_and(|at| at > now);
        match self.mode {
            Mode::Hidden if self.line_size.is_some() => self.go(Mode::Drop),
            Mode::Drop if !kept && self.line_size.is_none() => self.go(Mode::Hidden),
            Mode::Open if !kept && self.cause.folds_after().is_some() => self.go(self.rest()),
            Mode::Hidden | Mode::Drop | Mode::Open => {}
        }
        self.fold_at = self.fold_at.filter(|at| *at > now);
    }

    pub(crate) fn tick(&mut self, now: Instant, dt: f32) -> Pulse {
        self.settle(now);
        self.aim();
        let sized = self.width.step(dt) | self.height.step(dt);
        let moving = sized | self.strip.step(dt) | self.turn.step(dt) | self.step_leaving(dt);
        // A pointer that keeps the notch has nothing to wait for; one that holds something does not either.
        let next = sooner(self.reveal_at, self.fold_at.filter(|_| !self.held));
        Pulse::new(moving, next)
    }

    fn aim(&mut self) {
        // It leaves at the size it has, easing out of any growth it was closed in the middle of.
        let (width, height) = match self.mode {
            _ if self.is_leaving() => (self.width.value, self.height.value),
            Mode::Hidden => (self.width.target, 0.0),
            Mode::Drop => self.line_size.unwrap_or(layout::DROP),
            Mode::Open => self.page_size,
        };
        // It comes out of the edge at its own width.
        if self.height.value < 1.0 && self.mode != Mode::Hidden && self.leaving.is_none() {
            self.width.value = width.min(layout::OPEN.0);
        }
        self.width.set_target(width);
        self.height.set_target(height);
        let out = self.mode == Mode::Open && !self.is_leaving();
        self.strip.set_target(if out { layout::STRIP } else { 0.0 });
    }

    fn step_leaving(&mut self, dt: f32) -> bool {
        let depth = self.height.value + self.strip.value.max(0.0);
        let Some(leaving) = &mut self.leaving else {
            return false;
        };
        let moving = leaving.slide.step(dt);
        if leaving.slide.is_returning() {
            if !moving {
                self.leaving = None;
            }
            return moving;
        }
        if !leaving.slide.is_gone(depth) {
            return true;
        }
        self.leaving = None;
        for (spring, value) in [
            (&mut self.width, layout::DROP.0),
            (&mut self.height, 0.0),
            (&mut self.strip, 0.0),
            (&mut self.turn, 0.0),
        ] {
            *spring = Spring::new(value, SpringConfig::ISLAND);
        }
        self.mode != Mode::Hidden
    }

    pub fn look(&self) -> Look {
        let (width, height) = stretched(&self.width, &self.height);
        let seen = self.on_screen();
        let page = match seen {
            Mode::Open => page_shown(height, layout::OPEN.1, true),
            // Folding from open onto the line: the page goes first.
            Mode::Drop if self.width.value > layout::OPEN.0 * 0.9 => {
                page_shown(height, layout::OPEN.1, false)
            }
            Mode::Drop | Mode::Hidden => 0.0,
        };
        let line = match seen {
            Mode::Drop => peek_shown(height, self.height.target.max(layout::LINE)),
            Mode::Open | Mode::Hidden => 0.0,
        };
        let look = Look {
            width,
            height,
            lift: 0.0,
            strip: self.strip.value.max(0.0),
            reach: self.height.target.max(height),
            page,
            line,
            turn: self.turn.value,
        };
        let Some(leaving) = &self.leaving else {
            return look;
        };
        let (page, line) = match (leaving.slide.is_returning(), leaving.from) {
            (true, Mode::Open) => (page.max(leaving.shown), line),
            (true, Mode::Drop | Mode::Hidden) => (page, line),
            (false, Mode::Open) => (leaving.shown, 0.0),
            (false, Mode::Drop | Mode::Hidden) => (0.0, leaving.shown),
        };
        Look {
            height: height + leaving.slide.stretch(),
            lift: leaving.slide.lift(),
            reach: look.reach.max(leaving.reach),
            page,
            line,
            ..look
        }
    }
}
