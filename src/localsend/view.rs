//! The panel's layout, in Transform's style: what is sent, then the devices, or how the sending
//! goes.

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, IntoElement, Render, SharedString, Window,
    canvas, div, prelude::*, px, rgb, rgba,
};

use super::search::Found;
use super::{Panel, RADIUS, State, WIDTH};
use crate::icons::{Icon, icon};
use crate::os;
use crate::sheen;
use crate::transform::widgets::{ACCENT, BLUE, DIM, FAINT, button, note, primary};
use model::localsend::{Device, Kind};

pub(super) const PAD: f32 = 14.0;
/// About five devices; more scroll.
const LIST: f32 = 270.0;

pub(super) fn glyph(device: &Device) -> Icon {
    match device.kind {
        Kind::Mobile => Icon::Phone,
        Kind::Computer => Icon::Display,
    }
}

/// A round button's worth of picture before a line of text.
pub(super) fn badge(picture: Icon) -> Div {
    div()
        .flex_none()
        .size(px(36.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(10.0))
        .bg(rgba(FAINT))
        .child(icon(picture, 20.0, rgb(0xffffff)))
}

pub(super) fn lines(title: impl Into<SharedString>, under: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .child(
            div()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.into()),
        )
        .child(
            div()
                .truncate()
                .text_xs()
                .text_color(rgba(DIM))
                .child(under.into()),
        )
}

/// How far a transfer is, from 0 to 1.
pub(super) fn bar(done: f32) -> Div {
    div().h(px(6.0)).rounded_full().bg(rgba(0xffffff1f)).child(
        div()
            .h_full()
            .w(px((WIDTH - 2.0 * PAD) * done.clamp(0.0, 1.0)))
            .rounded_full()
            .bg(rgb(ACCENT)),
    )
}

/// The panel itself, around its content.
pub(super) fn shell(content: Div) -> Div {
    div()
        .size_full()
        .rounded(px(RADIUS))
        .bg(rgb(0x0c0c0e))
        .border_1()
        .border_color(rgba(0xffffff1f))
        .text_color(rgb(0xffffff))
        .text_sm()
        .child(content)
}

impl Panel {
    fn header(&self, cx: &mut Context<Self>) -> Div {
        let what = match self.paths.as_slice() {
            [one] => (one.file_name().unwrap_or(one.as_os_str()))
                .to_string_lossy()
                .into_owned(),
            many => format!("{} items", many.len()),
        };
        os::grab::handle(div())
            .flex()
            .items_center()
            .gap(px(10.0))
            // Occluded, or the panel's focus-on-click marks the press handled and no move starts.
            .occlude()
            .child(lines(format!("Send {what}"), "With LocalSend"))
            .child(
                div()
                    .id("close")
                    .occlude()
                    .flex_none()
                    .size(px(32.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(rgba(0xffffff1c))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgba(0xffffff2e)))
                    .child(icon(Icon::Close, 16.0, rgb(0xffffff)))
                    .on_click(cx.listener(|panel, _: &ClickEvent, window, _| panel.close(window))),
            )
    }

    fn devices(&self, cx: &mut Context<Self>) -> AnyElement {
        let help = if self.devices.is_empty() {
            "Looking for devices. Open LocalSend on the one to send to, on the same network."
        } else {
            "Not there? Open LocalSend on it, on the same network."
        };
        let rows = self.devices.iter().enumerate().map(|(at, found)| {
            let to = found.clone();
            let model = found.device.model.clone();
            div()
                .id(at)
                .flex()
                .items_center()
                .gap(px(10.0))
                .p(px(6.0))
                .rounded(px(sheen::ROW_RADIUS))
                .cursor_pointer()
                .when(at == self.at, |s| s.bg(rgba(FAINT)))
                .hover(|s| s.bg(rgba(0xffffff24)))
                .child(badge(glyph(&found.device)))
                .child(lines(
                    found.device.name.clone(),
                    model.unwrap_or_else(|| found.host.to_string()),
                ))
                .on_click(cx.listener(move |panel, _: &ClickEvent, _, cx| {
                    panel.at = at;
                    panel.send(to.clone(), None, cx);
                }))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .when(!self.devices.is_empty(), |s| {
                s.child(
                    div()
                        .id("devices")
                        .max_h(px(LIST))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .children(rows),
                )
            })
            .child(note(help))
            .into_any_element()
    }

    /// The device a sending is about, and what there is to say of it.
    fn about(to: &Found, says: impl Into<SharedString>) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(badge(glyph(&to.device)))
            .child(lines(to.device.name.clone(), says))
    }

    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        let column = div().flex().flex_col().gap(px(10.0));
        match &self.state {
            State::Choosing { .. } => self.devices(cx),
            State::Sending { to, progress, .. } => {
                let says = match progress {
                    Some(progress) => format!("Sending, {:.0}%", progress * 100.0),
                    None => "Waiting for them to accept".into(),
                };
                let stop = button("stop", "Cancel")
                    .on_click(cx.listener(|panel, _: &ClickEvent, _, _| panel.stop()));
                column
                    .child(Self::about(to, says).child(stop))
                    .child(bar(progress.unwrap_or(0.0)))
                    .into_any_element()
            }
            State::Pin { to, typed, wrong } => {
                let says = if *wrong {
                    "That wasn't its PIN"
                } else {
                    "It asks for its PIN"
                };
                let field = div()
                    .h(px(34.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .bg(rgba(0x00000066))
                    .border_1()
                    .border_color(rgb(BLUE))
                    .child(typed.clone())
                    .child(div().w(px(1.0)).h(px(15.0)).bg(rgb(0xffffff)));
                let ready = !typed.is_empty();
                column
                    .child(Self::about(to, says))
                    .child(field)
                    .child(primary("pin", "Send", ready).when(ready, |s| {
                        s.on_click(cx.listener(|panel, _: &ClickEvent, _, cx| panel.send_pin(cx)))
                    }))
                    .into_any_element()
            }
            State::Sent { to, took, of } => {
                let says = match (took, of) {
                    (1, 1) => "Sent".into(),
                    (took, of) if took == of => format!("Sent {of} files"),
                    (took, of) => format!("Sent {took} of {of} files, all they took"),
                };
                Self::about(to, says)
                    .child(icon(Icon::CheckCircle, 22.0, rgb(0x30d158)))
                    .into_any_element()
            }
            State::Failed { to, why } => {
                let again = to.clone();
                column
                    .child(Self::about(to, "Not sent"))
                    .child(div().text_xs().text_color(rgb(0xff453a)).child(why.clone()))
                    .child(primary("again", "Try again", true).on_click(cx.listener(
                        move |panel, _: &ClickEvent, _, cx| panel.send(again.clone(), None, cx),
                    )))
                    .child(div().flex().justify_center().child(
                        button("others", "Other devices").on_click(
                            cx.listener(|panel, _: &ClickEvent, _, cx| panel.choose_again(cx)),
                        ),
                    ))
                    .into_any_element()
            }
        }
    }
}

impl Render for Panel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        // Measures the laid-out content, so the window can be made exactly as tall.
        let measure = canvas(
            move |bounds, window, _| {
                let height = f32::from(bounds.size.height);
                window.on_next_frame(move |window, cx| {
                    this.update(cx, |panel, cx| panel.fit_height(height, window, cx))
                        .ok();
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let content = div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .p(px(PAD))
            .child(measure)
            .child(self.header(cx))
            .child(self.body(cx));
        shell(content)
            .id("panel")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
    }
}
