//! The settings page's Clipboard section: whether copies are kept, and for how long.

use gpui::{Context, Div, div, prelude::*};

use super::controls::{button, row, segments};
use super::page::{Effect, State};
use crate::settings::Setting;
use crate::{Island, clipboard};

impl State {
    fn keep(&mut self, days: u32) -> Option<Effect> {
        match clipboard::set_keep_days(days) {
            Ok(()) => self.keep_days = days,
            Err(err) => eprintln!("breve: could not change how long history is kept: {err}"),
        }
        Some(Effect::Redraw)
    }

    pub(super) fn clipboard_page(&self, cx: &mut Context<Island>) -> Div {
        let choices = clipboard::DAY_CHOICES.map(|days| (days, days_label(days).into()));
        let keep = segments("keep", choices, self.keep_days, cx, State::keep);
        let clear = button("settings-clear", "Clear", false).on_click(|_, _, cx| {
            cx.stop_propagation();
            clipboard::send(clipboard::Command::Clear);
        });
        div()
            .flex()
            .flex_col()
            .child(self.switch_row(Setting::Clipboard, cx))
            .child(row(
                "Keep history for",
                "Pinned entries are always kept",
                keep,
            ))
            .child(row(
                "Clear history",
                "Remove everything you haven't pinned",
                clear,
            ))
    }
}

fn days_label(days: u32) -> String {
    match days {
        0 => "Forever".into(),
        1 => "1 day".into(),
        n => format!("{n} days"),
    }
}
