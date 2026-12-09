//! The App launcher kit: Alt+Space (unless changed) opens the launcher. It is on in a new
//! lineup, has no card, and its index is readied when the kit starts so the first press isn't
//! the one that waits for the Start menu.

use gpui::{Context, Task};

use super::Kit;
use crate::Island;
use crate::launcher::{self, index, palette};

#[derive(Default)]
pub struct State {
    listening: Option<Task<()>>,
}

impl State {
    fn start(&mut self, cx: &mut Context<Island>) {
        index::load();
        let refreshed = index::refresh();
        cx.spawn(async move |_, _| while refreshed.recv().await.is_ok() {})
            .detach();
        let presses = launcher::activate();
        let task = cx.spawn(async move |_, cx| {
            while let Ok(previous) = presses.recv().await {
                if cx.update(|cx| palette::toggle(cx, previous)).is_err() {
                    break;
                }
            }
        });
        self.listening = Some(task);
    }
}

impl Kit for State {
    fn launched(&mut self, cx: &mut Context<Island>) {
        self.start(cx);
    }

    fn switched_on(&mut self, cx: &mut Context<Island>) {
        self.start(cx);
    }

    fn switched_off(&mut self, _cx: &mut Context<Island>) {
        launcher::deactivate();
        self.listening = None;
    }
}
