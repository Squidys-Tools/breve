//! Trying the notch's close out in the running app: its style, its time, what the page capsule
//! does and how slowly it plays, from the settings page's Motion section or `--do motion`. None of
//! it is saved: a restart is back to what breve ships with.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use gpui::{AsyncApp, Context, WeakEntity};

use crate::{Island, Mode, hud, settings};
use model::open_cause::OpenCause;
use model::pager::Page;
use model::slide;

static CLOSE: AtomicU32 = AtomicU32::new(0);
static CAPSULE: AtomicU32 = AtomicU32::new(0);
static MILLIS: AtomicU32 = AtomicU32::new(200);
static SLOWER: AtomicU32 = AtomicU32::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Close {
    Slide,
    /// The close from before the slide: the notch shrinks into the edge.
    Shrink,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Capsule {
    Tucks,
    Rides,
}

/// What a close can be watched on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Show {
    Home,
    Ledge,
    Kits,
    Store,
    Volume,
    /// Closed while it is still opening.
    Early,
    /// Opened again while it is closing.
    Caught,
}

/// One change to the trial, or a close to watch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    Close(Close),
    Capsule(Capsule),
    /// How long the open notch takes to leave; a small drop takes as much less as it ships with.
    Millis(u32),
    /// How many times slower the close plays.
    Slower(u32),
    Play(Show),
}

pub(crate) const MILLIS_CHOICES: [u32; 5] = [140, 200, 240, 300, 400];
pub(crate) const SLOWER_CHOICES: [u32; 4] = [1, 2, 4, 10];

impl Show {
    pub(crate) const ALL: [Show; 7] = [
        Show::Home,
        Show::Ledge,
        Show::Kits,
        Show::Store,
        Show::Volume,
        Show::Early,
        Show::Caught,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Show::Home => "Home",
            Show::Ledge => "Ledge",
            Show::Kits => "Kits",
            Show::Store => "Store",
            Show::Volume => "Volume",
            Show::Early => "Mid-open",
            Show::Caught => "Reopen",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Show::Home => "home",
            Show::Ledge => "ledge",
            Show::Kits => "kits",
            Show::Store => "store",
            Show::Volume => "volume",
            Show::Early => "early",
            Show::Caught => "caught",
        }
    }
}

impl Choice {
    /// The choice spelled by `words` in `breve --do motion <words>`.
    pub(crate) fn parse(words: &[&str]) -> Option<Self> {
        match words {
            ["slide"] => Some(Choice::Close(Close::Slide)),
            ["shrink"] => Some(Choice::Close(Close::Shrink)),
            ["tucks"] => Some(Choice::Capsule(Capsule::Tucks)),
            ["rides"] => Some(Choice::Capsule(Capsule::Rides)),
            ["time", millis] => {
                let millis = millis.parse().ok()?;
                (MILLIS_CHOICES.contains(&millis)).then_some(Choice::Millis(millis))
            }
            ["slower", times] => {
                let times = times.parse().ok()?;
                (SLOWER_CHOICES.contains(&times)).then_some(Choice::Slower(times))
            }
            ["play", show] => (Show::ALL.into_iter())
                .find(|each| each.id() == *show)
                .map(Choice::Play),
            _ => None,
        }
    }
}

pub(crate) fn close() -> Close {
    match CLOSE.load(Ordering::Relaxed) {
        0 => Close::Slide,
        _ => Close::Shrink,
    }
}

pub(crate) fn capsule() -> Capsule {
    match CAPSULE.load(Ordering::Relaxed) {
        0 => Capsule::Tucks,
        _ => Capsule::Rides,
    }
}

pub(crate) fn millis() -> u32 {
    MILLIS.load(Ordering::Relaxed)
}

pub(crate) fn slower() -> u32 {
    SLOWER.load(Ordering::Relaxed)
}

/// How long a notch `height` tall takes to leave, with the time being tried.
pub(super) fn duration(height: f32) -> f32 {
    slide::duration(height) * millis() as f32 / (slide::PAGE * 1000.0)
}

impl Island {
    /// How many times slower the island moves now: only a close is slowed, whether it leaves or
    /// folds onto the peek, not the way down to the next one.
    pub(super) fn slowed(&self) -> f32 {
        let closing = match self.mode {
            Mode::Open => false,
            Mode::Peek => self.is_leaving() || self.pager.shown,
            Mode::Hidden => true,
        };
        if closing { slower() as f32 } else { 1.0 }
    }

    pub(crate) fn try_motion(&mut self, choice: Choice, cx: &mut Context<Self>) {
        match choice {
            Choice::Close(close) => CLOSE.store(close as u32, Ordering::Relaxed),
            Choice::Capsule(capsule) => CAPSULE.store(capsule as u32, Ordering::Relaxed),
            Choice::Millis(millis) => MILLIS.store(millis, Ordering::Relaxed),
            Choice::Slower(times) => SLOWER.store(times, Ordering::Relaxed),
            Choice::Play(show) => {
                cx.spawn(async move |island, cx| play(show, &island, cx).await)
                    .detach();
            }
        }
        cx.notify();
    }
}

/// Close from what `show` names, then come back to the Motion section.
async fn play(show: Show, island: &WeakEntity<Island>, cx: &mut AsyncApp) {
    let wait = async |millis: u64, cx: &mut AsyncApp| {
        cx.background_executor()
            .timer(Duration::from_millis(millis))
            .await;
    };
    // Long enough for either close, at the speed it plays.
    let closed = 150 + 650 * u64::from(slower());
    let open = |island: &mut Island, cx: &mut Context<Island>| match show {
        Show::Home | Show::Early | Show::Caught => {
            island.open_tray(OpenCause::Opened, cx);
            island.turn_to(Page::Home, cx);
        }
        Show::Ledge => island.open_tray(OpenCause::Ledge, cx),
        Show::Kits => {
            island.open_tray(OpenCause::Opened, cx);
            island.turn_to(Page::Kits, cx);
        }
        Show::Store => island.open_store(cx),
        Show::Volume => island.update_hud(cx, |hud, mode, cx| {
            let level = hud::Event::Volume {
                level: 0.6,
                muted: false,
            };
            hud.show(level, mode, cx)
        }),
    };
    // These start from a notch that is away.
    let put_away = async |cx: &mut AsyncApp| {
        let was_up = island.update(cx, |island, cx| {
            island.fold(cx);
            island.on_screen() != Mode::Hidden
        });
        if was_up.unwrap_or(false) {
            wait(closed, cx).await;
        }
    };
    match show {
        Show::Home | Show::Ledge | Show::Kits | Show::Store => {
            island.update(cx, open).ok();
            wait(900, cx).await;
            island.update(cx, |island, cx| island.fold(cx)).ok();
        }
        Show::Volume => {
            put_away(cx).await;
            island.update(cx, open).ok();
            // A HUD folds by itself.
            wait(1500, cx).await;
        }
        Show::Early => {
            put_away(cx).await;
            island.update(cx, open).ok();
            wait(110, cx).await;
            island.update(cx, |island, cx| island.fold(cx)).ok();
        }
        Show::Caught => {
            island.update(cx, open).ok();
            wait(900, cx).await;
            island.update(cx, |island, cx| island.fold(cx)).ok();
            wait(90 * u64::from(slower()), cx).await;
            island.update(cx, open).ok();
            wait(1200, cx).await;
            island.update(cx, |island, cx| island.fold(cx)).ok();
        }
    }
    wait(closed + 350, cx).await;
    island
        .update(cx, |island, cx| {
            island.settings.show(settings::Section::Motion);
            island.open_tray(OpenCause::Settings, cx);
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_are_spelled_as_running_md_says() {
        let parse = |line: &str| Choice::parse(&line.split(' ').collect::<Vec<_>>());
        assert_eq!(parse("shrink"), Some(Choice::Close(Close::Shrink)));
        assert_eq!(parse("rides"), Some(Choice::Capsule(Capsule::Rides)));
        assert_eq!(parse("time 240"), Some(Choice::Millis(240)));
        assert_eq!(parse("slower 10"), Some(Choice::Slower(10)));
        assert_eq!(parse("play volume"), Some(Choice::Play(Show::Volume)));
        for bad in ["", "time", "time 7", "slower x", "play nothing"] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_time_shipped_is_the_first_one_tried() {
        assert_eq!(duration(152.0), slide::PAGE);
        assert_eq!(duration(32.0), slide::SMALL);
    }
}
