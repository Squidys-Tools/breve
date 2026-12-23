//! What the notch's body holds as it moves: the peek's line, and the open notch's page, each
//! fading as the notch grows open from the one to the other and folds back.

use gpui::{AnyElement, Context, Div, ScrollEvent, Window, div, prelude::*, px};

use crate::{Island, Mode};
use model::notch::{Notch, SETTLE};
use model::pager::Page;

impl Island {
    /// What the body of `notch`, this frame's, holds: the open notch's page while it is big
    /// enough, else the peek's line once it is tall enough to read. The line belongs to the
    /// peek alone: a notch folding away or opening passes through the peek's size empty.
    pub(super) fn body_content(
        &mut self,
        notch: &Notch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.shows_tray(notch.body_width, notch.height) {
            self.open_content(notch.height, cx).into_any_element()
        } else if self.on_screen() == Mode::Peek && notch.height >= 20.0 {
            self.peek_content(notch.height, window, cx)
                .into_any_element()
        } else {
            div().into_any_element()
        }
    }

    /// What the peek says: the HUD, the Glance, a kit's line, the playing title with
    /// its art, or what is on the ledge.
    /// It comes back as the notch folds onto it from open.
    fn peek_content(&self, height: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        div()
            .opacity(self.line_share(height))
            .child(self.peek_line(height, window, cx))
    }

    fn peek_line(&self, height: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if let Some(hud) = self.hud.peek(height, cx) {
            return div().child(hud);
        }
        if let Some(glances) = self.glance.peek(self.scale, window, cx) {
            return glances;
        }
        let count = self.ledge.len();
        if let Some(glance) = self.kits.peek(cx) {
            return glance.render(count);
        }
        if let Some(hint) = (self.media).peek_hint(count, self.media_shown(), cx) {
            return hint;
        }
        let label = match count {
            0 => "Breve".to_string(),
            n => format!("{n} on ledge"),
        };
        div().text_xs().child(label)
    }

    /// The player, over the sound outputs while their list is open, with a kit's pane beside it
    /// while one is; in a notch `height` tall this frame.
    fn home(&self, height: f32, cx: &mut Context<Self>) -> AnyElement {
        let badge = self.kits.badge(cx);
        let output = self.hud.output_button(cx);
        let player = self.media.player(self.media_shown(), badge, output, cx);
        let player = div()
            .w_full()
            .flex()
            .flex_col()
            .child(player)
            .children(self.hud.home_list(height, cx));
        let Some(pane) = self.kits.pane() else {
            return player.into_any_element();
        };
        div()
            .flex()
            .flex_row()
            .child(
                div()
                    .w(px(Mode::Open.size().0))
                    .flex_shrink_0()
                    .child(player),
            )
            .child(
                div()
                    .w(px(pane.width()))
                    .flex_shrink_0()
                    .child(pane.render(true, cx)),
            )
            .into_any_element()
    }

    /// The open notch, `height` tall this frame: the page that is up. After a page turn it slides
    /// in from the page's side; opening, it fades in and drops into place as the notch lands.
    fn open_content(&self, height: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // Fixed size and held to the notch's top, so it is revealed (not squashed or carried down)
        // while the pill springs open. The body centres it, hence the offset.
        let (w, h) = self.size_for(Mode::Open);
        let shown = self.page_share(height, self.mode == Mode::Open);
        let top = (h - height) / 2.0 - SETTLE * (1.0 - shown);
        let slide = self.pager.slide();
        let page = match self.pager.page() {
            Page::Home => self.home(height, cx),
            Page::Ledge => self.ledge_section(cx).into_any_element(),
            Page::Kits => match self.kits.stage() {
                Some(stage) => stage.render(cx),
                None => self.kits.page(self.kits_visible(), cx),
            },
            Page::Settings => self.settings.view(h, cx).into_any_element(),
        };
        div()
            .id("tray")
            .w(px(w))
            .h(px(h))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .relative()
            .top(px(top))
            .left(px(slide))
            .opacity(shown * (1.0 - (slide.abs() / 60.0).min(0.7)))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                this.on_scroll(event, window, cx);
            }))
            .child(page)
            // One that came as the notch was leaving drops down after it.
            .children(
                (self.mode != Mode::Peek)
                    .then(|| self.hud.over_tray())
                    .flatten(),
            )
    }
}
