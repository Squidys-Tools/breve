//! The Arrange windows kit, after Loop: while it is on, holding Caps Lock (or Right Ctrl) opens a
//! ring at the pointer that puts the window in front in a half, a third or a corner of the screen
//! (`crate::arrange`). It has no card.

use gpui::{Context, Task};

use super::Kit;
use crate::{Island, arrange, os};
use model::arrange::Trigger;
use model::kit_options::{Kind, Opt, Values};

/// Each gap on offer, logical pixels.
const GAPS: [u32; 3] = [0, 8, 16];

pub(super) const OPTIONS: &[Opt] = &[
    Opt {
        key: "hold",
        label: "Hold",
        line: "The key that opens the ring",
        kind: Kind::Choice {
            choices: &["Caps Lock", "Right Ctrl"],
            chosen: 0,
        },
    },
    Opt {
        key: "gap",
        label: "Gaps",
        line: "Room left between windows",
        kind: Kind::Choice {
            choices: &["None", "Small", "Large"],
            chosen: 0,
        },
    },
];

#[derive(Default)]
pub struct State {
    trigger: Trigger,
    listening: Option<Task<()>>,
}

impl State {
    fn start(&mut self, cx: &mut Context<Island>) {
        if self.listening.is_none() {
            os::arrange::listen(Some(self.trigger));
            self.listening = Some(arrange::listen(cx));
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
        os::arrange::listen(None);
        self.listening = None;
        arrange::stop(cx);
    }

    fn configure(&mut self, values: &Values) {
        self.trigger = match values.get("hold") {
            0 => Trigger::CapsLock,
            _ => Trigger::RightCtrl,
        };
        arrange::set_gap(GAPS.get(values.get("gap")).copied().unwrap_or_default());
        if self.listening.is_some() {
            os::arrange::listen(Some(self.trigger));
        }
    }
}
