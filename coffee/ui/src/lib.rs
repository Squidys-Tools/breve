//! breve's surfaces, drawn with Coffee. A view here reads the state in [`breve_core::App`] and turns
//! presses into its [`Act`]s; it decides nothing. What belongs to the system goes through [`Host`].

mod cards;
mod clip;
mod clip_detail;
pub mod clipboard;
mod controls;
mod drag;
mod files;
mod home;
mod hung;
mod icon;
mod keys;
mod kits;
pub mod launcher;
mod line;
mod notch;
mod palette;
mod panel;
mod pictures;
mod player;
mod playing;
mod reach;
mod settings;
mod slab;
mod stash;
mod style;
mod switch;
mod transform;

use std::time::Instant;

use breve_core::{Act, App, Ask, Event, Pulse};
use coffee::Cx;

pub use clipboard::ClipboardView;
pub use icon::{Icon, icon};
pub use launcher::LauncherView;
pub use notch::NotchView;
pub use player::PlayerView;
pub use reach::{reach, reach_in_corner, reach_in_player, reach_in_stash};
pub use stash::StashView;
pub use transform::{TransformView, transform_keys};

/// The operating system, as breve sees it: what it asks, and, through [`Breve::hear`], what it is told.
pub trait Host: 'static {
    /// Carry out `ask`. Anything it can answer at once goes in `answers`; the rest it says later.
    fn ask(&mut self, ask: Ask, answers: &mut Vec<Event>);

    /// Add to `answers` what has come of earlier asks by `now`, and say when to look again. A host that is told by the
    /// system has no need of it.
    fn due(&mut self, _now: Instant, _answers: &mut Vec<Event>) -> Option<Instant> {
        None
    }
}

/// A view that passes on what the person does in it.
pub(crate) trait Acts: 'static {
    fn act(&mut self, act: Act, cx: &mut Cx);
}

/// breve itself, shared by every surface of it that is open.
pub struct Breve {
    pub app: App,
    host: Box<dyn Host>,
}

impl Breve {
    pub fn new(host: impl Host) -> Self {
        Self {
            app: App::new(Instant::now()),
            host: Box::new(host),
        }
    }

    pub fn hear(&mut self, event: Event) {
        self.app.hear(event, Instant::now());
    }

    pub fn act(&mut self, act: Act) {
        self.app.act(act, Instant::now());
    }

    /// Bring breve to this moment, have its asks carried out, and say when it is next due.
    fn beat(&mut self) -> Pulse {
        let now = Instant::now();
        let mut pulse = self.app.tick(now);
        let mut answers = Vec::new();
        for ask in self.app.asks() {
            self.host.ask(ask, &mut answers);
        }
        let again = self.host.due(now, &mut answers);
        if !answers.is_empty() {
            for answer in answers {
                self.app.hear(answer, now);
            }
            pulse = self.app.tick(now);
        }
        match (pulse, again) {
            (Pulse::At(at), Some(again)) => Pulse::At(at.min(again)),
            (Pulse::Rest, Some(again)) => Pulse::At(again),
            (Pulse::Frame, _) | (_, None) => pulse,
        }
    }
}
