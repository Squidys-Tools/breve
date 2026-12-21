//! The Window switcher kit: while it is on, Alt+Tab opens breve's switcher (`crate::switcher`)
//! in place of Windows' own, and on Linux the desktop's binding of `breve --do switcher` does. On
//! in a new lineup; it has no card.

use gpui::{Context, Task};

use super::Kit;
use crate::Island;

#[derive(Default)]
pub struct State {
    listening: Option<Task<()>>,
}

impl State {
    fn start(&mut self, cx: &mut Context<Island>) {
        if self.listening.is_none() {
            self.listening = Some(crate::switcher::listen(cx));
        }
    }
}

impl Kit for State {
    fn launched(&mut self, cx: &mut Context<Island>) {
        self.start(cx);
    }

    fn switched_on(&mut self, cx: &mut Context<Island>) {
        self.start(cx);
    }

    fn switched_off(&mut self, cx: &mut Context<Island>) {
        self.listening = None;
        crate::switcher::stop(cx);
    }
}
