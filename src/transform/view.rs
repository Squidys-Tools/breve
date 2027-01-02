//! The panel's layout, after Droppy's: a header (the Transform icon, what is in it, close), the
//! files as thumbnails with an Add tile, the grid of actions that suit them, the chosen
//! action's options, and the button that runs it. While it runs, the result cards take over.

use gpui::{
    ClickEvent, Context, Div, FontWeight, IntoElement, ObjectFit, Render, Window, div, img,
    prelude::*, px, rgb, rgba,
};

use super::widgets::{CHOSEN, DIM, FAINT, INK, bar, button, primary, problem, tile};
use super::{Panel, State, THUMB, TILE, WIDTH};
use crate::controls;
use crate::frame::corner;
use crate::icons::{Icon, icon};
use crate::os;
use model::transform::{Action, actions, size, summary};

const PAD: f32 = 14.0;

fn glyph(action: Action) -> Icon {
    match action {
        Action::Compress => Icon::Compress,
        Action::Convert => Icon::Convert,
        Action::Resize => Icon::Resize,
        Action::Trim => Icon::Trim,
        Action::MakeGif => Icon::Gif,
        Action::RemoveBackground => Icon::RemoveBackground,
        Action::Rotate => Icon::Rotate,
        Action::RemoveMetadata => Icon::RemoveMetadata,
        Action::CombinePdf => Icon::Combine,
        Action::Zip => Icon::Zip,
        Action::Rename => Icon::Rename,
    }
}

/// The Transform icon: a page with a badge of arrows.
fn badge() -> Div {
    div()
        .relative()
        .flex_none()
        .size(px(36.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(10.0))
        .bg(rgba(FAINT))
        .child(icon(Icon::File, 22.0, rgb(0xffffff)))
        .child(
            div()
                .absolute()
                .right(px(4.0))
                .bottom(px(4.0))
                .size(px(14.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(rgb(CHOSEN))
                .child(icon(Icon::Convert, 10.0, rgb(INK))),
        )
}

impl Panel {
    fn header(&self, cx: &mut Context<Self>) -> Div {
        let bytes = self.files.iter().map(|f| f.bytes).sum();
        os::grab::handle(div())
            .flex()
            .items_center()
            .gap(px(10.0))
            // Occluded, or the panel's focus-on-click marks the press handled and no move starts.
            .occlude()
            .child(badge())
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Transform"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgba(DIM))
                            .child(summary(&self.kinds(), bytes)),
                    ),
            )
            .child(
                controls::round("close", Icon::Close, 32.0)
                    .occlude()
                    .cursor_pointer()
                    .on_click(cx.listener(|panel, _: &ClickEvent, _, cx| panel.close(cx))),
            )
    }

    fn files_row(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let running = self.running();
        let tiles =
            self.files.iter().enumerate().map(|(i, file)| {
                let name = file
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let picture = match &file.thumb {
                    Some(thumb) => img(thumb.clone())
                        .size_full()
                        .rounded(px(10.0))
                        .object_fit(ObjectFit::Fill)
                        .into_any_element(),
                    None => div().into_any_element(),
                };
                div()
                    .id(i)
                    .group("file")
                    .relative()
                    .w(px(TILE))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .w_full()
                            .h(px(THUMB))
                            .rounded(px(10.0))
                            .bg(rgba(FAINT))
                            .child(picture),
                    )
                    .child(
                        div()
                            .mt(px(5.0))
                            .w_full()
                            .text_center()
                            .text_size(px(11.0))
                            .line_height(px(14.0))
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(name),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .line_height(px(13.0))
                            .text_color(rgba(DIM))
                            .child(if file.bytes > 0 {
                                size(file.bytes)
                            } else {
                                String::new()
                            }),
                    )
                    .when(!running && self.files.len() > 1, |s| {
                        s.child(
                            div()
                                .id(("remove", i))
                                .absolute()
                                .top(px(-4.0))
                                .right(px(-4.0))
                                .size(px(16.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(rgb(0x3a3a3c))
                                .invisible()
                                .group_hover("file", |s| s.visible())
                                .child(icon(Icon::Close, 10.0, rgb(0xffffff)))
                                .on_click(cx.listener(move |panel, _: &ClickEvent, _, cx| {
                                    panel.remove(i, cx)
                                })),
                        )
                    })
            });
        let add = div()
            .id("add")
            .w(px(TILE))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .cursor_pointer()
            .child(
                div()
                    .w_full()
                    .h(px(THUMB))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(10.0))
                    .bg(rgba(FAINT))
                    .hover(|s| s.bg(rgba(0xffffff24)))
                    .child(icon(Icon::Add, 20.0, rgb(0xffffff))),
            )
            .child(
                div()
                    .mt(px(5.0))
                    .text_size(px(11.0))
                    .line_height(px(14.0))
                    .font_weight(FontWeight::MEDIUM)
                    .child("Add"),
            )
            .on_click(cx.listener(|panel, _: &ClickEvent, _, cx| panel.browse(cx)));
        div()
            .id("files")
            .flex()
            .gap(px(4.0))
            .pt(px(4.0))
            .overflow_x_scroll()
            .children(tiles)
            .when(!running, |s| s.child(add))
    }

    fn grid(&self, cx: &mut Context<Self>) -> Div {
        let tiles = actions(&self.kinds()).into_iter().map(|action| {
            tile(
                action.label(),
                glyph(action),
                action.label(),
                self.action == Some(action),
            )
            .on_click(cx.listener(move |panel, _: &ClickEvent, _, cx| panel.pick(action, cx)))
        });
        div()
            .flex()
            .flex_wrap()
            .gap_x(px(4.0))
            .gap_y(px(10.0))
            .children(tiles)
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let Some(action) = self.action else {
            return div();
        };
        match &self.state {
            // The cards show the run; the panel is hidden meanwhile.
            State::Running { .. } => {
                div().child(primary("run", self.button_label(action).0, false))
            }
            State::Fetching { progress, .. } => {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_xs()
                            .child("Getting FFmpeg…")
                            .child(button("cancel", "Cancel").on_click(
                                cx.listener(|panel, _: &ClickEvent, _, _| panel.cancel()),
                            )),
                    )
                    .child(bar(*progress, WIDTH - 2.0 * PAD))
            }
            State::Failed(message) => div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(problem(message.clone()))
                .child(self.run_button(action, cx)),
            State::Ready => self.run_button(action, cx),
        }
    }

    fn run_button(&self, action: Action, cx: &mut Context<Self>) -> Div {
        let (label, enabled) = self.button_label(action);
        div().child(primary("run", label, enabled).when(enabled, |s| {
            s.on_click(cx.listener(|panel, _: &ClickEvent, _, cx| panel.start(cx)))
        }))
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let options = self.options_card(cx);
        let content = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .p(px(PAD))
            .child(self.header(cx))
            .child(self.files_row(cx))
            .child(self.grid(cx))
            .children(options.map(|o| o.mt(px(2.0))))
            .child(self.footer(cx));
        corner::draw(self, content, window, cx)
            .id("panel")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_drop(cx.listener(|panel, paths: &gpui::ExternalPaths, _, cx| {
                panel.add(paths.paths().to_vec(), cx)
            }))
            .text_color(rgb(0xffffff))
            .text_sm()
    }
}
