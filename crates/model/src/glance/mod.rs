//! Glance: what is going on right now, held in a small notch while it lasts. A download
//! stays while it grows, or [`STALL`] after it stops (paused or failed); a finished one, or earbuds
//! coming and going, or a Focus mode phase running out, passes after [`LINGER`]. Earbuds connecting
//! first show as a card for [`CARD`], then shrink to the row. A zip or an extraction shows while it
//! runs, and a failed one for [`FAILED`]; text copied off the screen passes, or why there was none. A kit's countdown (a Focus mode phase, a stay awake)
//! lasts while the kit says it runs ([`Glances::sync_countdowns`]).
//! One that runs on (a download, a zip, a countdown) shows for [`GLIMPSE`], then tucks away. A
//! countdown comes back for its last [`FINALE`]; one with no known end comes back for [`FINALE`]
//! as it ends, as [`Glance::Ended`], or as the glance that follows it.
//! The notch shows the [`SHOWN`] at the front of those not tucked away, newest first.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::archive::Verb;
use crate::focus::Phase;
use crate::headset::{Form, Power};
use crate::hud::fell_low;

/// How many show at once, side by side.
pub const SHOWN: usize = 2;
/// How long a passing glance stays.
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
/// A countdown goes when its kit stops it; this only drops one that was never stopped.
pub const HELD: Duration = Duration::from_secs(24 * 3600);
/// How long one that runs on shows before it tucks away.
pub const GLIMPSE: Duration = Duration::from_secs(10);
/// How long a tucked one shows again before its known end, or once it has ended.
pub const FINALE: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Download(u64),
    /// A zip or an extraction of breve's own.
    Archive(u64),
    /// An audio device, by its container id, so its several endpoints count once.
    Device(String),
    Timer,
    /// The latest notification: a new one takes the last one's place.
    Notification,
    /// The last text copied off the screen.
    Text,
    /// A kit's countdown, by the kit's id.
    Countdown(&'static str),
}

/// What a kit counts down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Countdown {
    Focus,
    Break,
    Awake,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Glance {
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
    /// Text was read off the screen or a picture and copied; `line` is its first.
    TextCopied {
        line: String,
    },
    /// There was no text to copy, or it couldn't be read.
    NoText {
        why: String,
    },
    /// Running until `ends`, or until stopped.
    Countdown {
        what: Countdown,
        ends: Option<Instant>,
    },
    /// One that ran on with no known end, ended while it was tucked away.
    Ended(Box<Glance>),
}

/// Whether a glance runs on, and until when.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Runs {
    /// It passes by itself.
    Passing,
    Until(Instant),
    /// Until it ends, whenever that is.
    Open,
}

impl Glance {
    /// How long it stays after its last change.
    fn lasts(&self) -> Duration {
        match self {
            Glance::Downloading { .. } => STALL,
            Glance::Archiving { .. } => JOB,
            Glance::ArchiveFailed { .. } | Glance::NoText { .. } => FAILED,
            Glance::Notified { .. } => NOTICE,
            Glance::Countdown { .. } => HELD,
            Glance::Ended(_) => FINALE,
            Glance::Downloaded { .. }
            | Glance::Connected { .. }
            | Glance::Disconnected { .. }
            | Glance::PhaseOver { .. }
            | Glance::TextCopied { .. } => LINGER,
        }
    }

    /// A headset connecting opens with its card.
    fn opens_with_card(&self) -> bool {
        match self {
            Glance::Connected { .. } => true,
            Glance::Downloading { .. }
            | Glance::Downloaded { .. }
            | Glance::Disconnected { .. }
            | Glance::PhaseOver { .. }
            | Glance::Archiving { .. }
            | Glance::ArchiveFailed { .. }
            | Glance::Notified { .. }
            | Glance::TextCopied { .. }
            | Glance::NoText { .. }
            | Glance::Countdown { .. }
            | Glance::Ended(_) => false,
        }
    }

    /// Each one is new rather than an update of the last: it comes to the front, not in place.
    /// A countdown changes only when it is started, resumed or moves to its next phase.
    fn is_news(&self) -> bool {
        match self {
            Glance::Notified { .. }
            | Glance::TextCopied { .. }
            | Glance::NoText { .. }
            | Glance::Countdown { .. } => true,
            Glance::Downloading { .. }
            | Glance::Downloaded { .. }
            | Glance::Connected { .. }
            | Glance::Disconnected { .. }
            | Glance::PhaseOver { .. }
            | Glance::Archiving { .. }
            | Glance::ArchiveFailed { .. }
            | Glance::Ended(_) => false,
        }
    }

    fn runs(&self) -> Runs {
        match self {
            Glance::Downloading { .. } | Glance::Archiving { .. } => Runs::Open,
            Glance::Countdown { ends, .. } => ends.map_or(Runs::Open, Runs::Until),
            Glance::Downloaded { .. }
            | Glance::Connected { .. }
            | Glance::Disconnected { .. }
            | Glance::PhaseOver { .. }
            | Glance::ArchiveFailed { .. }
            | Glance::Notified { .. }
            | Glance::TextCopied { .. }
            | Glance::NoText { .. }
            | Glance::Ended(_) => Runs::Passing,
        }
    }
}

#[derive(Clone, Debug)]
struct Entry {
    key: Key,
    glance: Glance,
    /// While its card shows; it lingers from there.
    card_until: Option<Instant>,
    until: Instant,
    /// When it came to the front as what it is.
    since: Instant,
    /// Out of sight as of the last [`Glances::expire`].
    tucked: bool,
}

impl Entry {
    fn new(key: Key, glance: Glance, card_until: Option<Instant>, now: Instant) -> Self {
        let until = card_until.unwrap_or(now) + glance.lasts();
        Entry {
            key,
            glance,
            card_until,
            until,
            since: now,
            tucked: false,
        }
    }

    fn linger_from(&self, now: Instant) -> Instant {
        self.card_until.map_or(now, |card| card.max(now))
    }

    /// Out of sight at `now`: it ran on past its glimpse, and its end isn't near.
    fn tucks(&self, now: Instant) -> bool {
        let glimpsed = now >= self.since + GLIMPSE;
        match self.glance.runs() {
            Runs::Passing => false,
            Runs::Open => glimpsed,
            Runs::Until(ends) => glimpsed && now + FINALE < ends,
        }
    }

    /// When it next tucks away or comes back, after `now`.
    fn next_turn(&self, now: Instant) -> Option<Instant> {
        let back = match self.glance.runs() {
            Runs::Passing => return None,
            Runs::Open => None,
            Runs::Until(ends) => ends.checked_sub(FINALE),
        };
        [Some(self.since + GLIMPSE), back]
            .into_iter()
            .flatten()
            .filter(|at| *at > now)
            .min()
    }

    /// Going at `now` with no known end while tucked away: its end has yet to be seen.
    fn ends_unseen(&self, now: Instant) -> bool {
        self.glance.runs() == Runs::Open && self.tucks(now)
    }
}

#[derive(Clone, Default, Debug)]
pub struct Glances {
    /// Front first.
    entries: Vec<Entry>,
}

impl Glances {
    /// Show `glance` under `key`. A new one, or one that changed what it is (a download that
    /// finished), goes to the front; a download that only grew keeps its place, and a card
    /// keeps showing.
    pub fn set(&mut self, key: Key, glance: Glance, now: Instant) {
        let card = glance.opens_with_card().then_some(now + CARD);
        self.place(key, glance, card, now);
    }

    fn place(&mut self, key: Key, glance: Glance, card: Option<Instant>, now: Instant) {
        let at = self.entries.iter().position(|e| e.key == key);
        if let Some(at) = at {
            let entry = &mut self.entries[at];
            if std::mem::discriminant(&entry.glance) == std::mem::discriminant(&glance)
                && !glance.is_news()
            {
                entry.until = entry.linger_from(now) + glance.lasts();
                entry.glance = glance;
                return;
            }
            let was = self.entries.remove(at);
            let mut entry = Entry::new(key, glance, card, now);
            if was.ends_unseen(now) && entry.glance.runs() == Runs::Passing {
                // What it turned into is its end.
                entry.until = entry.until.max(now + FINALE);
            }
            self.entries.insert(0, entry);
            return;
        }
        self.entries.insert(0, Entry::new(key, glance, card, now));
    }

    /// Take the one at `at` away; tucked away with no known end, it comes back as ended.
    fn take(&mut self, at: usize, now: Instant) {
        let entry = self.entries.remove(at);
        if entry.ends_unseen(now) {
            let ended = Glance::Ended(Box::new(entry.glance));
            self.entries
                .insert(0, Entry::new(entry.key, ended, None, now));
        }
    }

    /// A connected device's battery moved from `was` to `power`: a showing glance updates in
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
            && let Glance::Connected { power: shown, .. } = &mut entry.glance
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
            self.place(key, Glance::Connected { name, form, power }, None, now);
        }
        low
    }

    /// Make the countdowns what the kits say runs: `live`, each under its key. One that changed
    /// updates in place, a new one comes to the front, and one no longer live goes. True if any
    /// did.
    pub fn sync_countdowns(&mut self, live: Vec<(Key, Glance)>, now: Instant) -> bool {
        let mut changed = false;
        while let Some(at) = self.entries.iter().position(|entry| match entry.glance {
            Glance::Countdown { .. } => !live.iter().any(|(key, _)| *key == entry.key),
            Glance::Downloading { .. }
            | Glance::Downloaded { .. }
            | Glance::Connected { .. }
            | Glance::Disconnected { .. }
            | Glance::PhaseOver { .. }
            | Glance::Archiving { .. }
            | Glance::ArchiveFailed { .. }
            | Glance::Notified { .. }
            | Glance::TextCopied { .. }
            | Glance::NoText { .. }
            | Glance::Ended(_) => false,
        }) {
            self.take(at, now);
            changed = true;
        }
        for (key, glance) in live {
            let same = (self.entries.iter()).any(|e| e.key == key && e.glance == glance);
            if !same {
                self.place(key, glance, None, now);
                changed = true;
            }
        }
        changed
    }

    /// Take one away at once (a cancelled download, a finished zip).
    pub fn remove(&mut self, key: &Key, now: Instant) {
        if let Some(at) = self.entries.iter().position(|e| &e.key == key) {
            self.take(at, now);
        }
    }

    /// Drop the ones whose time is up, close the cards whose time is up, and tuck away or bring
    /// back the ones that run on; true if any went.
    pub fn expire(&mut self, now: Instant) -> bool {
        let mut went = false;
        while let Some(at) = self.entries.iter().position(|e| e.until <= now) {
            self.take(at, now);
            went = true;
        }
        for entry in &mut self.entries {
            entry.card_until = entry.card_until.filter(|card| *card > now);
            entry.tucked = entry.tucks(now);
        }
        went
    }

    /// When, after `now`, the next one is due to go, its card to close, or one to tuck away or
    /// come back.
    pub fn next_expiry(&self, now: Instant) -> Option<Instant> {
        self.entries
            .iter()
            .flat_map(|e| [Some(e.until), e.card_until, e.next_turn(now)])
            .flatten()
            .min()
    }

    /// The card showing, if one is: it has the notch to itself.
    pub fn card(&self) -> Option<(&Key, &Glance)> {
        self.entries
            .iter()
            .find(|e| e.card_until.is_some())
            .map(|e| (&e.key, &e.glance))
    }

    pub fn shown(&self) -> impl Iterator<Item = (&Key, &Glance)> {
        (self.entries.iter())
            .filter(|e| !e.tucked)
            .take(SHOWN)
            .map(|e| (&e.key, &e.glance))
    }

    /// Something shows: none, or only ones tucked away, leave the notch to fold.
    pub fn showing(&self) -> bool {
        self.shown().next().is_some()
    }
}

#[cfg(test)]
mod tests;
