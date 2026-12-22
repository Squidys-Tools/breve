//! The settings page's About: the version, the update waiting, and where to read more.

use std::path::Path;

use gpui::{Context, Div, FontWeight, ObjectFit, div, img, prelude::*, px, rgba};

use super::controls::{DIM, HAIRLINE, button, grid, row};
use crate::island::chip::on_thread;
use crate::update::Way;
use crate::{Island, app_icon, log, os, update};

const SOURCE: &str = env!("CARGO_PKG_REPOSITORY");
const HELP: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/tree/main/docs/user");

pub(super) fn about(cx: &mut Context<Island>) -> Div {
    let ready = update::ready();
    let version = match &ready {
        Some(nightly) => {
            let state = match update::way() {
                Way::Swap(_) => "ready",
                Way::Package => "out",
            };
            format!(
                "Version {} · {} is {state}",
                update::VERSION,
                nightly.short()
            )
        }
        None => format!("Version {}", update::VERSION),
    };
    let badge = div()
        .size(px(40.0))
        .flex_none()
        .children(app_icon::render_image(96).map(|icon| {
            img(icon)
                .size_full()
                .object_fit(ObjectFit::Fill)
                .into_any_element()
        }));
    let restart = ready.map(|_| {
        let label = match update::way() {
            Way::Swap(_) => "Restart to update",
            Way::Package => "Download update",
        };
        button("settings-restart", label, true).on_click(cx.listener(|this, _, _, cx| {
            cx.stop_propagation();
            this.restart_into_update(cx);
        }))
    });
    let header = div()
        .flex()
        .items_center()
        .gap(px(14.0))
        .pt(px(4.0))
        .pb(px(10.0))
        .border_b_1()
        .border_color(rgba(HAIRLINE))
        .child(badge)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::BOLD)
                        .child("Breve"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgba(DIM))
                        .truncate()
                        .child(version),
                ),
        )
        .children(restart);
    let link = |id: &'static str, label: &'static str, description: &'static str, url| {
        let open = button(id, "Open", false).on_click(move |_, _, cx| {
            cx.stop_propagation();
            open_url(url);
        });
        row(label, description, open)
    };
    div().flex().flex_col().child(header).child(grid(vec![
        link("settings-source", "Source code", "On GitHub", SOURCE),
        link(
            "settings-help",
            "Help",
            "What each part of Breve does",
            HELP,
        ),
    ]))
}

/// `ShellExecute` pumps messages: off the UI thread.
fn open_url(url: &'static str) {
    on_thread("breve-open-url", move || {
        if !os::open_path(Path::new(url)) {
            log(&format!("open {url} failed"));
        }
    });
}
