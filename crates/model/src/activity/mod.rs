//! Live Activities: what is going on right now, held in a small notch while it lasts. A download
//! stays while it grows, or [`STALL`] after it stops (paused or failed); a finished one, or earbuds
//! coming and going, or a Pomodoro phase running out, passes after [`LINGER`]. Earbuds connecting
//! first show as a card for [`CARD`], then shrink to the row. A zip or an extraction shows while it
//! runs, and a failed one for [`FAILED`]. A droplet's countdown (a Pomodoro phase, a stay awake)
//! lasts while the droplet says it runs ([`Activities::sync_countdowns`]).
//! The notch shows the [`SHOWN`] at the front, newest first.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::archive::Verb;
use crate::headset::{Form, Power};
use crate::hud::fell_low;
use crate::pomodoro::Phase;

/// How many show at once, side by side.
pub const SHOWN: usize = 2;
/// How long a passing activity stays.
pub const LINGER: Duration = Duration::from_millis(3000);
/// How long a connected headset's card shows before it shrinks to its row.
pub const CARD: Duration = Duration::from_millis(3000);
/// How long a download that stopped growing stays: the browser keeps the partial file when it
/// pauses or fails, so it never says the download ended.
pub const STALL: Duration = Duration::from_secs(60);
/// A running zip or extraction ends with its result; this only drops one that stopped reporting.
pub const JOB: Duration = Duration::from_secs(600);
/// How long a failed zip or extraction says so.
pub const FAILED: Duration = Duration::from_secs(6);
/// How long a notification shows: long enough to read its title.
pub const NOTICE: Duration = Duration::from_secs(5);
/// A countdown goes when its droplet stops it; this only drops one that was never stopped.
pub const HELD: Duration = Duration::from_secs(24 * 3600);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Download(u64),
    /// A zip or an extraction of topsy's own.
    Archive(u64),
    /// An audio device, by its container id, so its several endpoints count once.
    Device(String),
    Timer,
    /// The latest notification: a new one takes the last one's place.
    Notification,
    /// A droplet's countdown, by the droplet's id.
    Countdown(&'static str),
}

/// What a droplet counts down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Countdown {
    Focus,
    Break,
    Awake,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Activity {
    Downloading {
        name: String,
        bytes: u64,
    },
    Downloaded {
        name: String,
        path: PathBuf,
    },
    Connected {
        name: String,
        form: Form,
        power: Option<Power>,
    },
    Disconnected {
        name: String,
        form: Form,
    },
    PhaseOver {
        ended: Phase,
    },
    Archiving {
        verb: Verb,
        name: String,
        percent: u8,
    },
    ArchiveFailed {
        verb: Verb,
        name: String,
    },
    /// A notification arrived; clicking it opens `app_id`.
    Notified {
        app_id: String,
        app: String,
        title: String,
    },
    /// Running until `ends`, or until stopped.
    Countdown {
        what: Countdown,
        ends: Option<Instant>,
    },
}

impl Activity {
    /// How long it stays after its last change.
    fn lasts(&self) -> Duration {
        match self {
            Activity::Downloading { .. } => STALL,
            Activity::Archiving { .. } => JOB,
            Activity::ArchiveFailed { .. } => FAILED,
            Activity::Notified { .. } => NOTICE,
            Activity::Countdown { .. } => HELD,
            Activity::Downloaded { .. }
            | Activity::Connected { .. }
            | Activity::Disconnected { .. }
            | Activity::PhaseOver { .. } => LINGER,
        }
    }

    /// A headset connecting opens with its card.
    fn opens_with_card(&self) -> bool {
        match self {
            Activity::Connected { .. } => true,
            Activity::Downloading { .. }
            | Activity::Downloaded { .. }
            | Activity::Disconnected { .. }
            | Activity::PhaseOver { .. }
            | Activity::Archiving { .. }
            | Activity::ArchiveFailed { .. }
            | Activity::Notified { .. }
            | Activity::Countdown { .. } => false,
        }
    }

    /// Each one is new rather than an update of the last: it comes to the front, not in place.
    fn is_news(&self) -> bool {
        match self {
            Activity::Notified { .. } => true,
            Activity::Downloading { .. }
            | Activity::Downloaded { .. }
            | Activity::Connected { .. }
            | Activity::Disconnected { .. }
            | Activity::PhaseOver { .. }
            | Activity::Archiving { .. }
            | Activity::ArchiveFailed { .. }
            | Activity::Countdown { .. } => false,
        }
    }
}

#[derive(Debug)]
struct Entry {
    key: Key,
    activity: Activity,
    /// While its card shows; it lingers from there.
    card_until: Option<Instant>,
    until: Instant,
}

impl Entry {
    fn linger_from(&self, now: Instant) -> Instant {
        self.card_until.map_or(now, |card| card.max(now))
    }
}

#[derive(Default, Debug)]
pub struct Activities {
    /// Front first.
    entries: Vec<Entry>,
}

impl Activities {
    /// Show `activity` under `key`. A new one, or one that changed what it is (a download that
    /// finished), goes to the front; a download that only grew keeps its place, and a card
    /// keeps showing.
    pub fn set(&mut self, key: Key, activity: Activity, now: Instant) {
        let card = activity.opens_with_card().then_some(now + CARD);
        self.place(key, activity, card, now);
    }

    fn place(&mut self, key: Key, activity: Activity, card: Option<Instant>, now: Instant) {
        let at = self.entries.iter().position(|e| e.key == key);
        if let Some(at) = at {
            let entry = &mut self.entries[at];
            if std::mem::discriminant(&entry.activity) == std::mem::discriminant(&activity)
                && !activity.is_news()
            {
                entry.until = entry.linger_from(now) + activity.lasts();
                entry.activity = activity;
                return;
            }
            self.entries.remove(at);
        }
        let until = card.unwrap_or(now) + activity.lasts();
        self.entries.insert(
            0,
            Entry {
                key,
                activity,
                card_until: card,
                until,
            },
        );
    }

    /// A connected device's battery moved from `was` to `power`: a showing activity updates in
    /// place, and a gone one comes back, without its card, only when its lowest battery falls
    /// below a low mark. True if anything changed.
    pub fn battery(
        &mut self,
        key: Key,
        (name, form): (String, Form),
        was: Option<Power>,
        power: Power,
        now: Instant,
    ) -> bool {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.key == key)
            && let Activity::Connected { power: shown, .. } = &mut entry.activity
        {
            *shown = Some(power);
            entry.until = entry.linger_from(now) + LINGER;
            return true;
        }
        let low = match (was.and_then(Power::lowest), power.lowest()) {
            (Some(was), Some(now)) => fell_low(was, now),
            _ => false,
        };
        if low {
            let power = Some(power);
            self.place(key, Activity::Connected { name, form, power }, None, now);
        }
        low
    }

    /// Make the countdowns what the droplets say runs: `live`, each under its key. One that changed
    /// updates in place, a new one comes to the front, and one no longer live goes. True if any
    /// did.
    pub fn sync_countdowns(&mut self, live: Vec<(Key, Activity)>, now: Instant) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| match entry.activity {
            Activity::Countdown { .. } => live.iter().any(|(key, _)| *key == entry.key),
            Activity::Downloading { .. }
            | Activity::Downloaded { .. }
            | Activity::Connected { .. }
            | Activity::Disconnected { .. }
            | Activity::PhaseOver { .. }
            | Activity::Archiving { .. }
            | Activity::ArchiveFailed { .. }
            | Activity::Notified { .. } => true,
        });
        let mut changed = self.entries.len() != before;
        for (key, activity) in live {
            let same = (self.entries.iter()).any(|e| e.key == key && e.activity == activity);
            if !same {
                self.place(key, activity, None, now);
                changed = true;
            }
        }
        changed
    }

    /// Take one away at once (a cancelled download).
    pub fn remove(&mut self, key: &Key) {
        self.entries.retain(|e| &e.key != key);
    }

    /// Drop the ones whose time is up and close the cards whose time is up; true if any went.
    pub fn expire(&mut self, now: Instant) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.until > now);
        for entry in &mut self.entries {
            entry.card_until = entry.card_until.filter(|card| *card > now);
        }
        self.entries.len() != before
    }

    /// When the next one is due to go, or its card to close.
    pub fn next_expiry(&self) -> Option<Instant> {
        self.entries
            .iter()
            .flat_map(|e| [Some(e.until), e.card_until])
            .flatten()
            .min()
    }

    /// The card showing, if one is: it has the notch to itself.
    pub fn card(&self) -> Option<(&Key, &Activity)> {
        self.entries
            .iter()
            .find(|e| e.card_until.is_some())
            .map(|e| (&e.key, &e.activity))
    }

    pub fn shown(&self) -> impl Iterator<Item = (&Key, &Activity)> {
        self.entries
            .iter()
            .take(SHOWN)
            .map(|e| (&e.key, &e.activity))
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests;
