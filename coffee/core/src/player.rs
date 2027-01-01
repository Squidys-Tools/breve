//! Now Playing: what plays, its art, the seek bar under the pointer and the level bars.

use std::sync::Arc;
use std::time::{Duration, Instant};

use model::levels::{self, BARS, Levels};
use model::media::{Event, NowPlaying, Progress, Repeat, Seek, Status, Timeline, Touch};

use crate::{Ask, Pulse, sooner};

/// A picture the system gave: premultiplied BGRA, 4 bytes a pixel.
#[derive(Clone, Debug)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub bgra: Arc<[u8]>,
}

impl Picture {
    /// Whether the two are the same picture, and not just alike.
    pub fn is(&self, other: &Picture) -> bool {
        Arc::ptr_eq(&self.bgra, &other.bgra)
    }

    /// The colour its most vivid parts add up to.
    pub fn accent(&self) -> Option<[u8; 3]> {
        levels::accent(&self.bgra)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Previous,
    PlayPause,
    Next,
    Shuffle,
    Repeat(Repeat),
}

#[derive(Clone, Copy, Debug)]
pub enum Act {
    Press(Press),
    /// The pointer on the seek bar.
    Touch(Touch),
}

#[derive(Default)]
pub struct Player {
    pub playing: NowPlaying,
    pub art: Option<Picture>,
    pub seek: Seek,
    levels: Levels,
    /// When the level bars are next due a reading.
    listen_at: Option<Instant>,
}

impl Player {
    pub(crate) fn hear(&mut self, event: Event) {
        if event.answers_seek() {
            self.seek.heard();
        }
        self.playing.apply(event);
    }

    pub(crate) fn peak(&mut self, level: f32) {
        self.levels.push(level);
    }

    pub(crate) fn act(&mut self, act: Act, now: Instant, asks: &mut Vec<Ask>) {
        match act {
            Act::Press(press) => asks.push(Ask::Media(press)),
            Act::Touch(touch) => {
                let progress = self.playing.progress(now);
                if let Some(position) = self.seek.touch(touch, progress) {
                    asks.push(Ask::Seek(position));
                    if let Some(Progress { length, .. }) = progress {
                        // The bar goes there at once; the app's own report follows.
                        let at = Timeline {
                            position,
                            length,
                            at: now,
                        };
                        self.playing.apply(Event::Sought(at));
                    }
                }
            }
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing.hint().is_some()
    }

    pub fn bars(&self) -> [f32; BARS] {
        self.levels.bars()
    }

    /// `home`: the player is on screen; `heard`: its level bars are, there or in the line.
    pub(crate) fn tick(
        &mut self,
        now: Instant,
        dt: f32,
        home: bool,
        heard: bool,
        asks: &mut Vec<Ask>,
    ) -> Pulse {
        let moving = self.seek.step(dt, home);
        if !(heard && self.is_playing()) {
            self.listen_at = None;
            self.levels.rest();
        } else if self.listen_at.is_none_or(|at| at <= now) {
            asks.push(Ask::Peak);
            self.listen_at = Some(now + Duration::from_millis(levels::FRAME_MS));
        }
        let second = (self.playing.progress(now))
            .filter(|p| home && self.is_playing() && p.elapsed < p.length)
            .map(|p| now + p.until_next_second());
        Pulse::new(moving, sooner(second, self.listen_at))
    }
}

/// Playing, paused or stopped, for a host that has only that to say.
pub fn status(playing: bool) -> Status {
    if playing {
        Status::Playing
    } else {
        Status::Paused
    }
}
