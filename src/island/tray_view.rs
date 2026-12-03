//! What the island shows: the peek's line, and the tray's page (Home's player, the shelf's header
//! and its chips, the widgets, or the settings).

mod shelf_view;

use std::time::Instant;

use gpui::{AnyElement, Context, Div, ScrollWheelEvent, Window, div, prelude::*, px};

use crate::droplets::{self, Droplet, Effect};
use crate::island::PEEK_LINGER;
use crate::{Island, Mode, activity, frame, hud, now_playing, settings, win32};
use model::media;
use model::pager::Page;
use model::tray_cause::TrayCause;

impl Island {
    /// Open the tray for `cause`, or, already open, turn to the page a drag or a drop is about.
    pub(crate) fn show_tray_for(&mut self, cause: TrayCause, cx: &mut Context<Self>) {
        self.tray_cause = cause;
        if self.mode == Mode::Tray && cause != TrayCause::Opened {
            self.turn_to(cause.page(), cx);
        }
        self.set_mode(Mode::Tray, cx);
    }

    /// The Widgets page is on screen: a card's redraws are worth booking.
    fn widgets_visible(&self) -> bool {
        self.mode == Mode::Tray && self.pager.page() == Page::Widgets
    }

    /// The one way into the droplets from their listeners and tasks: `update` changes their state,
    /// told whether the Widgets page is on screen, and the island does what it asks in turn.
    pub(crate) fn update_droplets(
        &mut self,
        cx: &mut Context<Self>,
        update: impl FnOnce(&mut droplets::State, bool, &mut Context<Self>) -> Option<Effect>,
    ) {
        let visible = self.widgets_visible();
        match update(&mut self.droplets, visible, cx) {
            Some(Effect::Pressed) => self.press = None,
            Some(Effect::Activity(key, activity)) => {
                self.update_activities(cx, |activities| {
                    activities.show(key, activity, Instant::now())
                });
            }
            Some(Effect::OpenStore) => self.open_store(cx),
            Some(Effect::Refit) if self.mode == Mode::Tray => self.set_mode(Mode::Tray, cx),
            Some(Effect::Refit) | None => {}
        }
        let live = self.droplets.live();
        self.update_activities(cx, |activities| {
            activities.sync_countdowns(live, Instant::now())
        });
    }

    /// The media session changed: every droplet hears it, on or off.
    pub(crate) fn media_to_droplets(&mut self, event: &media::Event, cx: &mut Context<Self>) {
        self.update_droplets(cx, |droplets, visible, cx| {
            droplets.media(event, visible, cx);
            None
        });
    }

    /// [`Self::update_droplets`] for one droplet, the one of type `D`.
    pub(crate) fn update_droplet<D: Droplet>(
        &mut self,
        cx: &mut Context<Self>,
        update: impl FnOnce(&mut D, bool, &mut Context<Self>) -> Option<Effect>,
    ) {
        self.update_droplets(cx, |droplets, visible, cx| {
            update(droplets.get_mut::<D>()?, visible, cx)
        });
    }

    fn media_shown(&self) -> now_playing::Shown {
        let tray = self.mode == Mode::Tray;
        now_playing::Shown {
            open: self.mode != Mode::Hidden,
            tray,
            player: tray && self.pager.page() == Page::Home,
            peek: self.mode == Mode::Peek,
        }
    }

    /// The one way into Now Playing from its listeners and tasks: `update` changes its state,
    /// told what of the island is on screen, and the island does what it asks in turn.
    pub(crate) fn update_media(
        &mut self,
        cx: &mut Context<Self>,
        update: impl FnOnce(
            &mut now_playing::Media,
            now_playing::Shown,
            &mut Context<Self>,
        ) -> Option<now_playing::Effect>,
    ) {
        let shown = self.media_shown();
        match update(&mut self.media, shown, cx) {
            Some(now_playing::Effect::Pressed) => self.press = None,
            Some(now_playing::Effect::Refit) => self.fit_tray(),
            Some(now_playing::Effect::PulledOut) => self.fold(cx),
            None => {}
        }
    }

    /// The one way into the settings page from its listeners: `update` changes its state, and
    /// the island applies what was changed.
    pub(crate) fn update_settings(
        &mut self,
        cx: &mut Context<Self>,
        update: impl FnOnce(&mut settings::State, &mut Context<Self>) -> Option<settings::Effect>,
    ) {
        match update(&mut self.settings, cx) {
            Some(settings::Effect::Setting(setting, on)) => self.on_setting(setting, on, cx),
            Some(settings::Effect::Lineup(lineup)) => {
                self.update_droplets(cx, |droplets, visible, cx| {
                    droplets.set_lineup(lineup, visible, cx)
                });
            }
            Some(settings::Effect::Options(at, values)) => {
                self.droplets.configure(at, &values);
            }
            Some(settings::Effect::Refit) if self.mode == Mode::Tray => {
                self.set_mode(Mode::Tray, cx)
            }
            Some(settings::Effect::Refit) => {}
            Some(settings::Effect::Redraw) | None => {}
        }
        cx.notify();
    }

    /// Open the tray on the settings page's Droplet Store, or turn to it there.
    pub(crate) fn open_store(&mut self, cx: &mut Context<Self>) {
        self.settings.open_store();
        self.open_tray(TrayCause::Settings, cx);
    }

    /// A click on the notch opens the tray, or the settings' About while the update HUD offers
    /// the update.
    pub(crate) fn clicked(&mut self, cx: &mut Context<Self>) {
        if self.hud.shows_update() {
            self.settings.show(settings::Section::About);
            self.open_tray(TrayCause::Settings, cx);
        } else if self.mode != Mode::Tray {
            self.open_tray(TrayCause::Opened, cx);
        }
    }

    /// The one way into the HUD from its listeners and tasks: `update` changes its state, told
    /// the island's mode, and the island does what it asks in turn.
    pub(crate) fn update_hud(
        &mut self,
        cx: &mut Context<Self>,
        update: impl FnOnce(&mut hud::State, Mode, &mut Context<Self>) -> Option<hud::Effect>,
    ) {
        let mode = self.mode;
        match update(&mut self.hud, mode, cx) {
            Some(hud::Effect::Shown) if self.mode == Mode::Tray => cx.notify(),
            Some(hud::Effect::Shown) => {
                // The HUD folds the notch itself; a collapse booked earlier must not cut it short.
                self.collapse_generation += 1;
                self.set_mode(Mode::Peek, cx);
            }
            Some(hud::Effect::Done) if self.mode != Mode::Peek => cx.notify(),
            Some(hud::Effect::Done)
                if self.resting() != Mode::Peek && self.hwnd.is_some_and(win32::cursor_over) =>
            {
                // Being looked at: back to the plain peek, which folds once the cursor leaves.
                self.set_mode(Mode::Peek, cx);
                self.schedule_collapse(PEEK_LINGER, cx);
            }
            Some(hud::Effect::Done) => self.set_mode(self.resting(), cx),
            None => {}
        }
    }

    /// The one way into the Live Activities from their listeners and tasks: `update` changes
    /// them, and the island does what they ask in turn.
    pub(crate) fn update_activities(
        &mut self,
        cx: &mut Context<Self>,
        update: impl FnOnce(&mut activity::State) -> Option<activity::Effect>,
    ) {
        match update(&mut self.activity) {
            Some(activity::Effect::Changed(now)) => self.activities_changed(now, cx),
            None => {}
        }
    }

    fn activities_changed(&mut self, now: Instant, cx: &mut Context<Self>) {
        let hwnd = self.hwnd;
        let hidden = self.rest == Mode::Hidden;
        (self.activity).refresh(now, hidden, || frame::fullscreen(hwnd), cx);
        match self.mode {
            // Each folds back to `resting` when it is done; the tray shows no activities.
            Mode::Tray => {}
            _ if self.hud.is_shown() => {}
            // Being looked at: keep the peek, sized to what it now shows.
            Mode::Peek if self.hwnd.is_some_and(win32::cursor_over) => {
                self.set_mode(Mode::Peek, cx)
            }
            _ => {
                let resting = self.resting();
                if self.mode == resting && resting != Mode::Peek {
                    // Hidden, so nothing of it is on screen to redraw.
                    return;
                }
                if self.mode != resting {
                    self.collapse_generation += 1;
                }
                self.set_mode(resting, cx);
            }
        }
    }

    /// Folded away, or held down in the peek by an activity: either way a drag up here opens it.
    pub(crate) fn at_rest(&self) -> bool {
        self.mode == Mode::Hidden || (self.mode == Mode::Peek && self.mode == self.resting())
    }

    /// What the island folds back to: the peek while an activity lasts, else its rest.
    pub(crate) fn resting(&self) -> Mode {
        if self.rest == Mode::Hidden && self.activity.hold_peek() {
            Mode::Peek
        } else {
            self.rest
        }
    }

    /// What the peek says: the HUD, the Live Activities, a droplet's line, the playing title with
    /// its art, or what is on the shelf.
    pub(crate) fn peek_content(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if let Some(hud) = self.hud.peek() {
            return hud;
        }
        if let Some(activities) = self.activity.peek(self.scale, window, cx) {
            return activities;
        }
        let count = self.shelf.len();
        if let Some(glance) = self.droplets.peek(cx) {
            return glance.render(count);
        }
        if let Some(hint) = (self.media).peek_hint(count, self.media_shown(), cx) {
            return hint;
        }
        let label = match count {
            0 => "topsy".to_string(),
            n => format!("{n} on shelf"),
        };
        div().text_xs().child(label)
    }

    /// Fold back to rest now, cancelling any collapse already scheduled (Escape, the tray icon).
    pub(crate) fn fold(&mut self, cx: &mut Context<Self>) {
        self.collapse_generation += 1;
        self.set_mode(self.resting(), cx);
    }

    /// Whether the notch body, `width` × `height` this frame, holds the tray's pages.
    pub(crate) fn shows_tray(&mut self, width: f32, height: f32) -> bool {
        let peek = big(self.size_for(Mode::Peek));
        self.pager.shown = holds_tray(self.pager.shown, self.mode, big((width, height)), peek);
        self.pager.shown
    }

    /// The notch body's size for `mode`; the tray's is its page's, never narrower than the plain
    /// tray.
    pub(crate) fn size_for(&self, mode: Mode) -> (f32, f32) {
        let (w, h) = mode.size();
        if mode == Mode::Peek && self.hud.is_shown() {
            return crate::hud::SIZE;
        }
        if mode == Mode::Peek
            && let Some(size) = self.activity.size()
        {
            return size;
        }
        if mode != Mode::Tray {
            return (w, h);
        }
        let (page_w, page_h) = match self.pager.page() {
            Page::Home => {
                let pane = self.droplets.pane().map_or(0.0, |pane| pane.width());
                (w + pane, now_playing::HEIGHT)
            }
            Page::Shelf => (frame::SHELF_WIDTH, h),
            Page::Widgets => self.droplets.size(),
            Page::Settings => (settings::WIDTH, self.settings.height(h)),
        };
        (w.max(page_w), page_h)
    }

    /// Advance every spring of the island's; true while any still moves.
    pub(crate) fn step_springs(&mut self, dt: f32) -> bool {
        let size = self.width.step(dt) | self.height.step(dt);
        size | self.pager.step(dt) | self.droplets.step(dt) | self.settings.step(dt)
    }

    /// Spring to the size the mode and its page want, and the page capsule out or away.
    pub(crate) fn retarget(&mut self) {
        let (w, h) = self.size_for(self.mode);
        self.width.set_target(w);
        self.height.set_target(h);
        self.pager.show_capsule(self.mode == Mode::Tray);
        if self.mode != Mode::Tray || self.pager.page() != Page::Settings {
            self.settings.stop_recording();
        }
        if !self.widgets_visible() {
            self.droplets.hidden();
        }
    }

    /// The tray has just opened: on the page its cause wants, nothing picked on the shelf.
    pub(crate) fn opened(&mut self, cx: &mut Context<Self>) {
        self.shelf.deselect();
        let page = self.tray_cause.page();
        self.pager.opened(page);
        self.page_shown(page, cx);
    }

    /// `page` has come on screen: what it shows is brought up to date.
    pub(crate) fn page_shown(&mut self, page: Page, cx: &mut Context<Self>) {
        match page {
            Page::Settings => self.settings.shown(),
            Page::Widgets => self.droplets.shown(cx),
            Page::Home | Page::Shelf => {}
        }
    }

    /// The open tray springs to its page's size when it changes under it: the first file lands,
    /// a widget goes on.
    pub(crate) fn fit_tray(&mut self) {
        if self.mode == Mode::Tray {
            self.retarget();
        }
    }

    /// The player, with a droplet's pane beside it while one is open.
    fn home(&self, cx: &mut Context<Self>) -> AnyElement {
        let badge = self.droplets.badge(cx);
        let player = self.media.player(self.media_shown(), badge, cx);
        let Some(pane) = self.droplets.pane() else {
            return player.into_any_element();
        };
        div()
            .flex()
            .flex_row()
            .child(
                div()
                    .w(px(Mode::Tray.size().0))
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

    /// The expanded tray: the page that is up. After a page turn it slides in from the page's
    /// side.
    pub(crate) fn tray_content(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // Fixed size and centred in the window, so it is revealed (not squashed) while the
        // pill springs open.
        let (w, h) = self.size_for(Mode::Tray);
        let slide = self.pager.slide();
        let page = match self.pager.page() {
            Page::Home => self.home(cx),
            Page::Shelf => self.shelf_section(cx).into_any_element(),
            Page::Widgets => self.droplets.page(self.widgets_visible(), cx),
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
            .left(px(slide))
            .opacity(1.0 - (slide.abs() / 60.0).min(0.7))
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, window, cx| {
                this.on_scroll(event, window, cx);
            }))
            .child(page)
            .children(self.hud.over_tray())
    }
}

/// A notch body the tray's pages fit in.
fn big((width, height): (f32, f32)) -> bool {
    width > 260.0 && height > 70.0
}

/// The tray's pages fill a `big` notch while it is open, and while it folds from them unless the
/// peek takes that room itself (a headset's card). A card shrinking to its row never shows them.
fn holds_tray(shown: bool, mode: Mode, big: bool, peek_is_big: bool) -> bool {
    big && (mode == Mode::Tray || (shown && !(mode == Mode::Peek && peek_is_big)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tray_shows_while_open_and_folding_but_never_in_a_card() {
        assert!(holds_tray(false, Mode::Tray, true, false), "opening");
        assert!(holds_tray(true, Mode::Hidden, true, false), "folding away");
        assert!(
            holds_tray(true, Mode::Peek, true, false),
            "folding to the peek"
        );
        assert!(!holds_tray(true, Mode::Hidden, false, false), "folded");
        assert!(
            !holds_tray(true, Mode::Peek, true, true),
            "folding onto a card"
        );
        assert!(!holds_tray(false, Mode::Peek, true, true), "the card");
        assert!(
            !holds_tray(false, Mode::Peek, true, false),
            "the card shrinking, or a HUD"
        );
    }
}
