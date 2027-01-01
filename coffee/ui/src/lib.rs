//! breve's surfaces, drawn with Coffee. A view here reads the state in [`breve_core::App`] and turns
//! presses into its [`Act`]s; it decides nothing. What belongs to the system goes through [`Host`].

mod files;
mod home;
mod icon;
mod kits;
mod line;
mod notch;
mod settings;
mod style;
mod switch;

use std::time::Instant;

use breve_core::{Act, App, Ask, Event, Pulse};

pub use icon::{Icon, icon};
pub use notch::NotchView;

/// The operating system, as breve sees it: what it asks, and, through [`Breve::hear`], what it is told.
pub trait Host: 'static {
    /// Carry out `ask`. Anything it can answer at once goes in `answers`; the rest it says later.
    fn ask(&mut self, ask: Ask, answers: &mut Vec<Event>);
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
        if !answers.is_empty() {
            for answer in answers {
                self.app.hear(answer, now);
            }
            pulse = self.app.tick(now);
        }
        pulse
    }
}
