//! What Coffee's asks act on: the time, its timers, its words, its pictures and the brush.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::editor::Editor;
use crate::letters::Letters;
use crate::paint::Painter;
use crate::pictures::Pictures;

pub struct Desk {
    started: Instant,
    /// Coffee asked for a frame.
    pub wants_frame: bool,
    pub timers: HashMap<u32, Instant>,
    /// The pointer's shape, by its name in CSS.
    pub cursor: String,
    /// The text field with the keyboard, if one has it.
    pub editor: Option<Editor>,
    pub letters: Letters,
    pub pictures: Pictures,
    /// Once there is a window to draw in.
    pub painter: Option<Painter>,
}

thread_local! {
    static DESK: RefCell<Desk> = RefCell::new(Desk {
        started: Instant::now(),
        wants_frame: false,
        timers: HashMap::new(),
        cursor: String::new(),
        editor: None,
        letters: Letters::new(),
        pictures: Pictures::default(),
        painter: None,
    });
}

/// Begin finding fonts, which goes on beside the rest of starting up.
pub fn start() {
    with(|_| {});
}

/// Never held across a call into Coffee, which asks for more before it returns.
pub fn with<R>(act: impl FnOnce(&mut Desk) -> R) -> R {
    DESK.with_borrow_mut(act)
}

impl Desk {
    /// Seconds on the clock that frames carry.
    pub fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    pub fn schedule(&mut self, token: u32, after: Duration) {
        self.timers.insert(token, Instant::now() + after);
    }

    pub fn next_timer(&self) -> Option<Instant> {
        self.timers.values().min().copied()
    }

    /// The timers that are due, each given once.
    pub fn due(&mut self) -> Vec<u32> {
        let now = Instant::now();
        let due: Vec<u32> = self
            .timers
            .extract_if(|_, at| *at <= now)
            .map(|(token, _)| token)
            .collect();
        due
    }
}
