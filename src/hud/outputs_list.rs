//! How the sound switcher looks: the volume's drop that opens into the list of outputs, the same list
//! under the player on Home, and Home's button for it.

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, MouseButton, MouseDownEvent, Stateful, div,
    prelude::*, px, rgb, rgba,
};

use super::switcher::{BOTTOM, Place, ROW, TOP};
use super::view::{cell, icon};
use super::{Effect, GREEN, RED, SIZE, State};
use crate::icons::{self, Icon};
use crate::sheen;
use crate::{Island, now_playing};
use model::notch::{Notch, list_shown};
use model::outputs::Kind;

/// Either side of the rows, in the drop and on Home.
const SIDE: f32 = 8.0;
const HOME_SIDE: f32 = 12.0;
const DIM: u32 = 0xffffff99;
const MARK: u32 = 0xffffff2e;
const HOVER: u32 = 0xffffff14;
/// Over the drop's glass, so the low rows read over a white window.
const SHADE: u32 = 0x00000038;

impl State {
    /// The volume's drop, `height` tall this frame: `line`, which opens the list, and the list
    /// under it, held to the notch's top as it grows.
    pub(super) fn volume_drop(
        &self,
        line: Div,
        height: f32,
        cx: &mut Context<Island>,
    ) -> AnyElement {
        let line = line
            .id("hud-outputs")
            .cursor_pointer()
            .hover(|style| style.bg(rgba(0xffffff0d)))
            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                cx.stop_propagation();
                this.update_hud(cx, |hud, _, cx| hud.toggle(Place::Drop, cx));
            }));
        if !self.switcher.grew(Place::Drop) {
            return line.into_any_element();
        }
        let list = self.switcher.full_height();
        let full = SIZE.1 + list;
        div()
            .w(px(SIZE.0))
            .h(px(full))
            .flex_shrink_0()
            .relative()
            // The body centres it, hence the offset.
            .top(px((full - height) / 2.0))
            .flex()
            .flex_col()
            .child(line)
            .children(
                self.list(SIZE.1, height, SIDE, cx)
                    .map(|rows| self.shaded(rows, SIZE.1, height)),
            )
            .into_any_element()
    }

    /// The list under the player, in a notch `height` tall this frame.
    pub(crate) fn home_list(&self, height: f32, cx: &mut Context<Island>) -> Option<AnyElement> {
        if !self.switcher.grew(Place::Home) {
            return None;
        }
        let rows = self.list(now_playing::HEIGHT, height, HOME_SIDE, cx)?;
        Some(
            self.shaded(rows, now_playing::HEIGHT, height)
                .into_any_element(),
        )
    }

    /// `rows` over the shade, which ends where the notch does this frame and is as round there.
    fn shaded(&self, rows: AnyElement, base: f32, height: f32) -> Div {
        div()
            .h(px(self.switcher.full_height()))
            .flex_shrink_0()
            .relative()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h(px((height - base).max(0.0)))
                    .rounded_b(px(Notch::new(0.0, height, false).radius))
                    .bg(rgba(SHADE)),
            )
            .child(rows)
    }

    /// Home's button for the list, beside the one that floats the player.
    pub(crate) fn output_button(&self, cx: &mut Context<Island>) -> Option<Stateful<Div>> {
        if !self.switcher.outputs.is_choice() {
            return None;
        }
        let glyph = self.playing()?;
        let colour = match self.switcher.is_open(Place::Home) {
            true => rgb(0xebebeb),
            false => rgba(0xffffff80),
        };
        let button = div()
            .id("home-outputs")
            .size_full()
            .rounded(px(10.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|style| style.bg(rgba(HOVER)))
            .child(icons::icon(glyph, 18.0, colour))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _window, cx| cx.stop_propagation()),
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                cx.stop_propagation();
                this.update_hud(cx, |hud, _, cx| hud.toggle(Place::Home, cx));
            }));
        Some(button)
    }

    /// The icon of the output playing, at the end of the volume's line, and that it opens.
    pub(super) fn playing_glyph(&self) -> Option<Div> {
        let glyph = self.playing()?;
        let turned = self.switcher.is_open(Place::Drop);
        Some(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(icons::icon(glyph, 16.0, rgba(0xffffffbf)))
                .child(
                    icons::icon(Icon::ChevronDown, 9.0, rgba(0xffffff80))
                        .when(turned, |chevron| chevron.opacity(0.0)),
                ),
        )
    }

    /// The icon of the output playing.
    fn playing(&self) -> Option<Icon> {
        let outputs = &self.switcher.outputs;
        Some(glyph(outputs.list().get(outputs.playing()?)?.kind))
    }

    /// The outputs' rows, `side` in from either side, as much as shows in a notch `height` tall
    /// this frame that is `base` tall without them.
    fn list(
        &self,
        base: f32,
        height: f32,
        side: f32,
        cx: &mut Context<Island>,
    ) -> Option<AnyElement> {
        let switcher = &self.switcher;
        let shown = list_shown(height, base, base + switcher.full_height());
        if shown <= 0.0 {
            return None;
        }
        let mark = div()
            .absolute()
            .top(px(switcher.mark.value * ROW))
            .left_0()
            .right_0()
            .h(px(ROW - 2.0))
            .rounded(px(sheen::ROW_RADIUS))
            .bg(rgba(MARK));
        let hover = cx.listener(|this, hovered: &bool, _window, cx| {
            this.update_hud(cx, |hud, _, _| {
                hud.switcher.hovered = *hovered;
                None
            });
        });
        let rows = (0..switcher.outputs.list().len()).filter_map(|at| self.output_row(at, cx));
        Some(
            div()
                .id("outputs")
                .mt(px(TOP))
                .mx(px(side))
                .h(px(switcher.rows()))
                .overflow_y_scroll()
                .track_scroll(&switcher.scroll)
                .on_hover(hover)
                .opacity(shown)
                .text_size(px(12.0))
                .child(
                    div()
                        .relative()
                        .w_full()
                        .when(switcher.scrolls(), |rows| rows.pb(px(BOTTOM)))
                        .child(mark)
                        .children(rows),
                )
                .into_any_element(),
        )
    }

    fn output_row(&self, at: usize, cx: &mut Context<Island>) -> Option<Stateful<Div>> {
        let outputs = &self.switcher.outputs;
        let output = outputs.list().get(at)?;
        let end = match (outputs.playing() == Some(at), output.battery) {
            (true, _) => Some(icon(Icon::Tick).into_any_element()),
            (false, Some(percent)) => {
                let fill = if percent <= 20 { RED } else { GREEN };
                let gauge = div().flex().items_center().gap(px(6.0));
                let text = div().text_color(rgba(DIM)).child(format!("{percent}%"));
                Some(
                    gauge
                        .child(text)
                        .child(cell(percent, fill))
                        .into_any_element(),
                )
            }
            (false, None) => None,
        };
        let row = div()
            .id(("output", at))
            .relative()
            .h(px(ROW))
            .pb(px(2.0))
            .cursor_pointer()
            .child(
                div()
                    .size_full()
                    .px(px(10.0))
                    .rounded(px(sheen::ROW_RADIUS))
                    .hover(|style| style.bg(rgba(HOVER)))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(icon(glyph(output.kind)))
                    .child(name_of(outputs.label(at)))
                    .children(end),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _window, cx| cx.stop_propagation()),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                cx.stop_propagation();
                this.update_hud(cx, |hud, _, cx| {
                    hud.pick(at, cx);
                    Some(Effect::Refit)
                });
            }));
        Some(row)
    }
}

fn name_of(name: String) -> Div {
    div()
        .flex_1()
        .min_w(px(0.0))
        .font_weight(FontWeight::MEDIUM)
        // Not `truncate`: GPUI keeps a no-wrap text's first measure, so it would never cut.
        .line_clamp(1)
        .text_ellipsis()
        .child(name)
}

fn glyph(kind: Kind) -> Icon {
    match kind {
        Kind::Speaker => Icon::Speaker,
        Kind::Headphones => Icon::Headphones,
        Kind::StemBuds => Icon::StemBuds,
        Kind::Buds => Icon::Buds,
        Kind::Screen => Icon::Display,
    }
}
