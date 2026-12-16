//! The AI stats card, after T3 Code's usage page: what your coding agents' tokens would have
//! cost at API prices, the tokens by kind, your time and streak, over a month of days as columns.
//! A click turns it from cost to tokens, then to Codex's plan limits when Codex reports them; the
//! chip in its corner picks today, the last 7 days or the last 30. The transcripts are read on a
//! thread of their own when the Kits page shows (`scan`), at most every [`RESCAN`]; the rules
//! are in `model::ai_stats`.

mod paint;
mod prices;
mod scan;
mod view;

use std::time::{Duration, Instant};

use gpui::{AnyElement, Context};

use super::{Card, Kit};
use crate::log::LogErr;
use crate::os::clock;
use crate::{Island, log};
use model::ai_stats::{Period, Report};
use scan::Scanner;

const WIDTH: f32 = 288.0;
/// The transcripts are read again when the Kits page shows this long after the last read.
const RESCAN: Duration = Duration::from_secs(30);
/// What each agent's tokens are drawn in, as on the cliproxy panel.
const CLAUDE: u32 = 0xf48e73;
const CODEX: u32 = 0x7fadfb;

/// Which side of the card shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    Cost,
    Tokens,
    Limits,
}

pub struct State {
    face: Face,
    period: Period,
    report: Option<Report>,
    /// Home between reads; out on the reading thread while one runs.
    scanner: Option<Scanner>,
    scanned: Option<Instant>,
    /// Bumped when switched off, so a read that was running then is dropped.
    generation: u64,
}

impl Default for State {
    fn default() -> Self {
        State {
            face: Face::Cost,
            period: Period::Today,
            report: None,
            scanner: Some(Scanner::new(clock::utc_offset())),
            scanned: None,
            generation: 0,
        }
    }
}

impl State {
    /// Read what the agents wrote since the last read, unless a read runs already or one was
    /// just done.
    fn scan(&mut self, cx: &mut Context<Island>) {
        if self.scanned.is_some_and(|at| at.elapsed() < RESCAN) {
            return;
        }
        let Some(mut scanner) = self.scanner.take() else {
            return;
        };
        let generation = self.generation;
        let (sender, receiver) = async_channel::bounded(1);
        let spawned = std::thread::Builder::new()
            .name("breve-ai-stats".into())
            .spawn(move || {
                let started = Instant::now();
                let report = scanner.scan();
                log(&format!("ai stats read in {:?}", started.elapsed()));
                sender.send_blocking((scanner, report)).log_err();
            });
        if let Err(err) = spawned {
            eprintln!("breve: no AI stats thread: {err}");
            self.scanner = Some(Scanner::new(clock::utc_offset()));
            return;
        }
        cx.spawn(async move |this, cx| {
            let Ok((scanner, report)) = receiver.recv().await else {
                return;
            };
            this.update(cx, |island, cx| {
                island.update_kit(cx, |stats: &mut State, visible, cx| {
                    if stats.generation == generation {
                        stats.scanner = Some(scanner);
                        stats.scanned = Some(Instant::now());
                        // Limits that have all reset since leave nothing to turn to.
                        if stats.face == Face::Limits && report.limits.is_empty() {
                            stats.face = Face::Cost;
                        }
                        stats.report = Some(report);
                        if visible {
                            cx.notify();
                        }
                    }
                    None
                });
            })
            .ok();
        })
        .detach();
    }

    /// The next side: cost, tokens, then the limits while Codex reports any.
    fn turn(&mut self) {
        self.face = match self.face {
            Face::Cost => Face::Tokens,
            Face::Tokens if self.has_limits() => Face::Limits,
            Face::Tokens | Face::Limits => Face::Cost,
        };
    }

    fn has_limits(&self) -> bool {
        self.report.as_ref().is_some_and(|r| !r.limits.is_empty())
    }
}

impl Kit for State {
    fn shown(&mut self, cx: &mut Context<Island>) {
        self.scan(cx);
    }

    fn switched_off(&mut self, _cx: &mut Context<Island>) {
        self.generation += 1;
        self.report = None;
        self.scanned = None;
        self.face = Face::Cost;
        self.period = Period::Today;
        // A read that is still out is dropped when it comes home.
        self.scanner = Some(Scanner::new(clock::utc_offset()));
    }

    fn card(&self) -> Option<&dyn Card> {
        Some(self)
    }
}

impl Card for State {
    fn width(&self) -> f32 {
        WIDTH
    }

    fn render(&self, _visible: bool, cx: &mut Context<Island>) -> AnyElement {
        self.draw(cx)
    }
}
