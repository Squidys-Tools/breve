//! Now Playing: what the system's current media session reports, reduced to what the island
//! shows. The glue (`src/now_playing/session.rs`) turns each WinRT event into an [`Event`]; nothing here
//! ticks, so a song playing costs nothing until the app reports a change. The position is
//! carried forward from the app's last report when it is drawn, at the moment it is drawn.

mod seek;

use std::time::{Duration, Instant};

pub use seek::{Seek, Touch};

/// Longest title or artist kept, in characters. The row truncates to its width anyway; this
/// only stops an app's runaway string (a page title, a whole lyric) from being shaped at all.
const MAX_CHARS: usize = 120;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Track {
    pub title: String,
    /// Empty when the app gives none, or gives the title again.
    pub artist: String,
}

impl Track {
    pub fn new(title: &str, artist: &str) -> Self {
        let title = clean(title);
        let mut artist = clean(artist);
        if artist == title {
            artist.clear();
        }
        Self { title, artist }
    }
}

/// One line, single-spaced, at most [`MAX_CHARS`] (an ellipsis marks the cut).
fn clean(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let line = words.join(" ");
    match line.char_indices().nth(MAX_CHARS) {
        Some((cut, _)) => format!("{}…", line[..cut].trim_end()),
        None => line,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// Stopped, closed, opening or changing: nothing to show.
    #[default]
    Idle,
    Playing,
    Paused,
}

/// Which buttons the app currently accepts, and where its shuffle and repeat are: `None` when
/// it takes no such toggle, so the player leaves the button out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Controls {
    pub previous: bool,
    pub play_pause: bool,
    pub next: bool,
    /// It takes a place to play from, so its progress bar can be dragged.
    pub seek: bool,
    pub shuffle: Option<bool>,
    pub repeat: Option<Repeat>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    /// The whole album or playlist.
    List,
    Track,
}

impl Repeat {
    /// What a press on the repeat button asks for, in Spotify's order: off, all, one.
    pub fn next(self) -> Self {
        match self {
            Repeat::Off => Repeat::List,
            Repeat::List => Repeat::Track,
            Repeat::Track => Repeat::Off,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// There is no current session any more.
    Gone,
    Track(Track),
    Playback {
        status: Status,
        controls: Controls,
        /// When the app reported it.
        at: Instant,
    },
    /// Where the track is; `None` when the app gives no length (a live stream).
    Timeline(Option<Timeline>),
    /// The app was asked to play from here: the bar goes there without waiting for its report.
    Sought(Timeline),
    /// It would not: the bar goes back.
    SeekRefused,
    /// The shown session's app, while there are others to switch to.
    Source(Option<String>),
}

impl Event {
    /// Whether a seek asked for before it is now in what the player shows, or lost.
    pub fn answers_seek(&self) -> bool {
        match self {
            Event::Sought(_) | Event::SeekRefused | Event::Track(_) | Event::Gone => true,
            Event::Playback { .. } | Event::Timeline(_) | Event::Source(_) => false,
        }
    }
}

/// The app's report of where the track was at `at`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeline {
    pub position: Duration,
    pub length: Duration,
    pub at: Instant,
}

/// The progress bar: how far in, out of how long.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub elapsed: Duration,
    pub length: Duration,
}

impl Progress {
    pub fn fraction(self) -> f32 {
        (self.elapsed.as_secs_f32() / self.length.as_secs_f32()).clamp(0.0, 1.0)
    }

    pub fn remaining(self) -> Duration {
        self.length.saturating_sub(self.elapsed)
    }

    /// How long until the elapsed time reads a new second: when the times next need a redraw.
    /// A hair past it, so a timer that fires on time doesn't land just short.
    pub fn until_next_second(self) -> Duration {
        let into = Duration::from_nanos(self.elapsed.subsec_nanos().into());
        Duration::from_secs(1) - into + Duration::from_millis(5)
    }
}

/// A duration as a player shows it: `1:29`, or `1:02:09` past the hour.
pub fn clock(d: Duration) -> String {
    let s = d.as_secs();
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// The open notch's row: what is playing and which buttons work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card<'a> {
    pub title: &'a str,
    pub artist: Option<&'a str>,
    pub playing: bool,
    pub controls: Controls,
    /// The app playing, while there are others to switch to.
    pub source: Option<&'a str>,
}

#[derive(Debug, Default)]
pub struct NowPlaying {
    track: Option<Track>,
    status: Status,
    controls: Controls,
    timeline: Option<Timeline>,
    /// Where the track was before a seek the app hasn't answered.
    before_seek: Option<Timeline>,
    source: Option<String>,
}

impl NowPlaying {
    /// Take in an event; true when what the island shows changed.
    pub fn apply(&mut self, event: Event) -> bool {
        // The hint is drawn from the card, so the card alone tells.
        let before = self.card().map(Card::owned);
        match event {
            Event::Gone => *self = Self::default(),
            Event::Track(track) => {
                if self.track.as_ref() != Some(&track) {
                    self.timeline = None;
                    self.before_seek = None;
                }
                self.track = Some(track);
            }
            Event::Playback {
                status,
                controls,
                at,
            } => {
                // Apps don't always report the position when playback stops or starts: hold it
                // where it got to, and carry it forward from now.
                if (status == Status::Playing) != (self.status == Status::Playing)
                    && let Some(t) = self.timeline
                {
                    self.timeline = Some(Timeline {
                        position: self.position(t, at),
                        at,
                        ..t
                    });
                }
                self.status = status;
                self.controls = controls;
            }
            Event::Timeline(timeline) => {
                // A report from before the held position is stale.
                let fresh = match (timeline, self.timeline) {
                    (Some(new), Some(old)) => new.at >= old.at,
                    _ => true,
                };
                let changed = fresh && self.timeline != timeline;
                if changed {
                    self.timeline = timeline;
                    self.before_seek = None;
                }
                return changed && self.card().is_some();
            }
            Event::Sought(to) => {
                // Several in a row all go back to where the first one left.
                self.before_seek = self.before_seek.or(self.timeline);
                self.timeline = Some(to);
                return self.card().is_some();
            }
            Event::SeekRefused => {
                let Some(before) = self.before_seek.take() else {
                    return false;
                };
                self.timeline = Some(before);
                return self.card().is_some();
            }
            Event::Source(source) => self.source = source,
        }
        before != self.card().map(Card::owned)
    }

    fn position(&self, t: Timeline, now: Instant) -> Duration {
        let ran = match self.status {
            Status::Playing => now.saturating_duration_since(t.at),
            _ => Duration::ZERO,
        };
        (t.position + ran).min(t.length)
    }

    /// Where the card's track is at `now`, when the app says how long it is.
    pub fn progress(&self, now: Instant) -> Option<Progress> {
        self.card()?;
        let t = self.timeline.filter(|t| !t.length.is_zero())?;
        Some(Progress {
            elapsed: self.position(t, now),
            length: t.length,
        })
    }

    /// Shown in the open notch while a titled track is playing or paused; stopped shows nothing.
    pub fn card(&self) -> Option<Card<'_>> {
        let track = self.track.as_ref().filter(|t| !t.title.is_empty())?;
        if self.status == Status::Idle {
            return None;
        }
        Some(Card {
            title: &track.title,
            artist: (!track.artist.is_empty()).then_some(track.artist.as_str()),
            playing: self.status == Status::Playing,
            controls: self.controls,
            source: self.source.as_deref(),
        })
    }

    /// The peek's hint: the title, only while it is actually playing.
    pub fn hint(&self) -> Option<&str> {
        self.card().filter(|c| c.playing).map(|c| c.title)
    }
}

impl Card<'_> {
    fn owned(self) -> (String, Option<String>, bool, Controls, Option<String>) {
        let artist = self.artist.map(str::to_owned);
        let source = self.source.map(str::to_owned);
        (
            self.title.to_owned(),
            artist,
            self.playing,
            self.controls,
            source,
        )
    }
}

#[cfg(test)]
mod tests;
