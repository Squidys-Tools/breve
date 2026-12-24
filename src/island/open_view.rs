//! How the island opens and folds: the entry points features reach it through, the size each mode
//! and page wants, and the springs that take it there. The ledge's page is drawn in `ledge_view`.

pub(super) mod ledge_view;

use std::time::{Duration, Instant};

use gpui::Context;

use crate::island::{COLLAPSE_AFTER_LEAVE, PEEK_LINGER, REVEAL_AFTER};
use crate::kits::{self, Effect, Kit};
use crate::{Island, Mode, frame, glance, hud, now_playing, os, reveal, settings, update};
use model::media;
use model::open_cause::OpenCause;
use model::pager::Page;
use model::spring::SpringConfig;

/// Long enough for the settings page's widest close to settle before the update starts.
const UPDATE_CLOSE: Duration = Duration::from_millis(650);

impl Island {
    /// Open the notch for `cause`, or, already open, turn to the page a drag or a drop is about.
    pub(crate) fn show_open_for(&mut self, cause: OpenCause, cx: &mut Context<Self>) {
        self.open_cause = cause;
        if self.mode == Mode::Open && cause != OpenCause::Opened {
            self.turn_to(cause.page(), cx);
        }
        self.set_mode(Mode::Open, cx);
    }

    /// The Kits page is on screen: a card's redraws are worth booking.
    pub(super) fn kits_visible(&self) -> bool {
        self.on_screen() == Mode::Open && self.pager.page() == Page::Kits
    }

    /// The one way into the kits from their listeners and tasks: `update` changes their state,
    /// told whether the Kits page is on screen, and the island does what it asks in turn.
    pub(crate) fn update_kits(
        &mut self,
        cx: &mut Context<Self>,
        update: impl FnOnce(&mut kits::State, bool, &mut Context<Self>) -> Option<Effect>,
    ) {
        let visible = self.kits_visible();
        match update(&mut self.kits, visible, cx) {
            Some(Effect::Pressed) => self.press = None,
            Some(Effect::Glance(key, glance)) => {
                self.update_glances(cx, |glances| glances.show(key, glance, Instant::now()));
            }
            Some(Effect::OpenStore) => self.open_store(cx),
            Some(Effect::Park(paths)) => {
                self.add_paths(paths, cx);
            }
            Some(Effect::ShowKits) => {
                let shown = self.kits_visible();
                self.open_tray(OpenCause::Kits, cx);
                if shown {
                    self.kits.shown(cx);
                    self.retarget();
                }
            }
            Some(Effect::Refit) if self.mode == Mode::Open => self.set_mode(Mode::Open, cx),
            Some(Effect::Refit) | None => {}
        }
        let live = self.kits.live();
        self.update_glances(cx, |glances| glances.sync_countdowns(live, Instant::now()));
    }

    /// The media session changed: every kit hears it, on or off.
    pub(crate) fn media_to_kits(&mut self, event: &media::Event, cx: &mut Context<Self>) {
        self.update_kits(cx, |kits, visible, cx| {
            kits.media(event, visible, cx);
            None
        });
    }

    /// [`Self::update_kits`] for one kit, the one of type `D`.
    pub(crate) fn update_kit<D: Kit>(
        &mut self,
        cx: &mut Context<Self>,
        update: impl FnOnce(&mut D, bool, &mut Context<Self>) -> Option<Effect>,
    ) {
        self.update_kits(cx, |kits, visible, cx| {
            update(kits.get_mut::<D>()?, visible, cx)
        });
    }

    pub(super) fn media_shown(&self) -> now_playing::Shown {
        let on_screen = self.on_screen();
        let tray = on_screen == Mode::Open;
        now_playing::Shown {
            open: on_screen != Mode::Hidden,
            tray,
            player: tray && self.pager.page() == Page::Home,
            peek: on_screen == Mode::Peek,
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
                self.update_kits(cx, |kits, visible, cx| kits.set_lineup(lineup, visible, cx));
            }
            Some(settings::Effect::Options(at, values)) => {
                self.kits.configure(at, &values);
            }
            #[cfg(target_os = "linux")]
            Some(settings::Effect::PickFile) => settings::pick_file(cx),
            Some(settings::Effect::PickFolder) => settings::pick_folder(cx),
            Some(settings::Effect::ReadFiles) => settings::read_files(cx),
            Some(settings::Effect::Refit) if self.mode == Mode::Open => {
                self.set_mode(Mode::Open, cx)
            }
            Some(settings::Effect::Refit) => {}
            Some(settings::Effect::Redraw) | None => {}
        }
        cx.notify();
    }

    /// Open the notch on the settings page's Kit Store, or turn to it there.
    pub(crate) fn open_store(&mut self, cx: &mut Context<Self>) {
        self.settings.open_store();
        self.open_tray(OpenCause::Settings, cx);
    }

    /// A click on the notch opens the notch, or the settings' About while the update HUD offers
    /// the update.
    pub(crate) fn clicked(&mut self, cx: &mut Context<Self>) {
        if self.hud.shows_update() {
            self.settings.show(settings::Section::About);
            self.open_tray(OpenCause::Settings, cx);
        } else if self.mode != Mode::Open {
            self.open_tray(OpenCause::Opened, cx);
        }
    }

    /// Close the notch first, then install the waiting update. The install itself is off the UI
    /// thread; the wait is so the close isn't cut short by the restart.
    pub(crate) fn restart_into_update(&mut self, cx: &mut Context<Self>) {
        self.fold(cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(UPDATE_CLOSE).await;
            this.update(cx, update::restart).ok();
        })
        .detach();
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
            Some(hud::Effect::Shown) if self.mode == Mode::Open => cx.notify(),
            Some(hud::Effect::Shown) => {
                // The HUD folds the notch itself; a collapse booked earlier must not cut it short.
                self.collapse_generation += 1;
                self.set_mode(Mode::Peek, cx);
            }
            Some(hud::Effect::Done) if self.mode != Mode::Peek => cx.notify(),
            Some(hud::Effect::Done)
                if self.resting() != Mode::Peek && self.hwnd.is_some_and(os::cursor_over) =>
            {
                // Being looked at: back to the plain peek, which folds once the cursor leaves.
                self.set_mode(Mode::Peek, cx);
                self.schedule_collapse(PEEK_LINGER, cx);
            }
            Some(hud::Effect::Done) => self.set_mode(self.resting(), cx),
            Some(hud::Effect::Refit) if self.mode == Mode::Hidden => {}
            Some(hud::Effect::Refit) => {
                self.retarget();
                cx.notify();
            }
            Some(hud::Effect::ShowHome) => {
                self.turn_to(Page::Home, cx);
                self.retarget();
                self.schedule_collapse(COLLAPSE_AFTER_LEAVE, cx);
                cx.notify();
            }
            None => {}
        }
        self.let_go_unless_leaving(cx);
    }

    /// The one way into the Glance from their listeners and tasks: `update` changes
    /// them, and the island does what they ask in turn.
    pub(crate) fn update_glances(
        &mut self,
        cx: &mut Context<Self>,
        update: impl FnOnce(&mut glance::State) -> Option<glance::Effect>,
    ) {
        if self.mode == Mode::Peek {
            self.glance.keep();
        }
        match update(&mut self.glance) {
            Some(glance::Effect::Changed(now)) => self.glances_changed(now, cx),
            None => {}
        }
        self.let_go_unless_leaving(cx);
    }

    fn glances_changed(&mut self, now: Instant, cx: &mut Context<Self>) {
        let hwnd = self.hwnd;
        let hidden = self.rest == Mode::Hidden;
        (self.glance).refresh(now, hidden, || frame::fullscreen(hwnd), cx);
        match self.mode {
            // Each folds back to `resting` when it is done; the open notch shows no glances.
            Mode::Open => {}
            _ if self.hud.is_shown() => {}
            // Being looked at: keep the peek, sized to what it now shows.
            Mode::Peek if self.hwnd.is_some_and(os::cursor_over) => self.set_mode(Mode::Peek, cx),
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

    /// Bring the notch down if the cursor is still resting on the edge after a moment, so
    /// sweeping across the top of the screen doesn't flash it: open, or with *Open on hover*
    /// off, just the peek, to click.
    pub(crate) fn schedule_reveal(&mut self, cx: &mut Context<Self>) {
        // The pointer was flicked up here to arrange a window.
        if crate::arrange::is_up(cx) {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REVEAL_AFTER).await;
            this.update(cx, |this, cx| {
                if !this.at_edge || this.mode != Mode::Hidden || frame::fullscreen(this.hwnd) {
                } else if reveal::opens_on_hover() {
                    this.open_tray(OpenCause::Hovered, cx);
                } else {
                    this.set_mode(Mode::Peek, cx);
                    this.schedule_collapse(PEEK_LINGER, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn on_hover(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if self.is_in_hand() || self.mode == self.resting() {
        } else if self.mode == Mode::Peek {
            // The linger re-checks the cursor itself, so it needs no "leave", which a cursor
            // flicked off the top edge doesn't always deliver.
            if !hovered && !self.hud.is_shown() {
                self.schedule_collapse(PEEK_LINGER, cx);
            }
        } else if hovered && self.hwnd.is_some_and(os::cursor_over) {
            // Here: don't fold. Asked, as GPUI hit-tests a stale point after a Wayland leave.
            self.collapse_generation += 1;
        } else {
            self.schedule_collapse(COLLAPSE_AFTER_LEAVE, cx);
        }
    }

    /// Folded away, or held down in the peek by a glance: either way a drag up here opens it.
    pub(crate) fn at_rest(&self) -> bool {
        self.mode == Mode::Hidden || (self.mode == Mode::Peek && self.mode == self.resting())
    }

    /// What the island folds back to: the peek while a glance lasts, else its rest.
    pub(crate) fn resting(&self) -> Mode {
        if self.rest == Mode::Hidden && self.glance.hold_peek() {
            Mode::Peek
        } else {
            self.rest
        }
    }

    /// Fold back to rest now, cancelling any collapse already scheduled (Escape, the tray icon).
    pub(crate) fn fold(&mut self, cx: &mut Context<Self>) {
        self.collapse_generation += 1;
        self.set_mode(self.resting(), cx);
    }

    /// Whether the notch body, `width` × `height` this frame, holds the open notch's pages.
    /// Leaving, it goes with what it had.
    pub(crate) fn shows_tray(&mut self, width: f32, height: f32) -> bool {
        if self.is_leaving() {
            return self.on_screen() == Mode::Open && self.pager.shown;
        }
        let peek = big(self.size_for(Mode::Peek));
        self.pager.shown = holds_open(self.pager.shown, self.mode, big((width, height)), peek);
        self.pager.shown
    }

    /// The notch body's size for `mode`; the open notch's is its page's, never narrower than the plain
    /// open size.
    pub(crate) fn size_for(&self, mode: Mode) -> (f32, f32) {
        let (w, h) = mode.size();
        if mode == Mode::Peek && self.hud.is_shown() {
            return self.hud.size();
        }
        if mode == Mode::Peek
            && let Some(size) = self.glance.size()
        {
            return size;
        }
        if mode != Mode::Open {
            return (w, h);
        }
        let (page_w, page_h) = match self.pager.page() {
            Page::Home => {
                let pane = self.kits.pane().map_or(0.0, |pane| pane.width());
                (w + pane, now_playing::HEIGHT + self.hud.home_height())
            }
            Page::Ledge => (frame::LEDGE_WIDTH, h),
            Page::Kits => match self.kits.stage() {
                Some(stage) => stage.size(),
                None => self.kits.size(),
            },
            Page::Settings => (settings::WIDTH, self.settings.height(h)),
        };
        (w.max(page_w), page_h)
    }

    /// Advance every spring of the island's; true while any still moves.
    pub(crate) fn step_springs(&mut self, dt: f32) -> bool {
        let size = self.width.step(dt) | self.height.step(dt);
        let size = size | self.hud.step(dt);
        let paged = self.pager.step(dt);
        self.frame.hold(self.pager.held());
        size | paged | self.kits.step(dt) | self.settings.step(dt)
    }

    /// Spring to the size the mode and its page want, and the page capsule out or away. The notch
    /// opens with a little bounce and folds onto the peek without one. Leaving, it keeps the size
    /// it has until it is off the screen.
    pub(crate) fn retarget(&mut self) {
        if !self.is_leaving() {
            self.aim();
        }
        if self.mode != Mode::Open || self.pager.page() != Page::Settings {
            self.settings.stop_recording();
        }
        if !self.kits_visible() {
            self.kits.hidden();
        }
    }

    fn aim(&mut self) {
        let (w, h) = self.size_for(self.mode);
        let motion = match (self.mode, self.pager.shown) {
            (Mode::Open, _) => SpringConfig::OPEN,
            (Mode::Hidden | Mode::Peek, true) => SpringConfig::FOLD,
            (Mode::Peek, false) if self.hud.is_shown() => self.hud.motion(),
            (Mode::Hidden | Mode::Peek, false) => SpringConfig::ISLAND,
        };
        for (spring, target) in [(&mut self.width, w), (&mut self.height, h)] {
            spring.set_config(motion);
            spring.set_target(target);
        }
        self.pager.show_capsule(self.mode == Mode::Open);
    }

    /// The open notch has just opened: on the page its cause wants, nothing picked on the ledge.
    pub(crate) fn opened(&mut self, cx: &mut Context<Self>) {
        self.ledge.deselect();
        let page = self.open_cause.page();
        self.pager.opened(page);
        self.hud.home_opened();
        self.page_shown(page, cx);
    }

    /// `page` has come on screen: what it shows is brought up to date.
    pub(crate) fn page_shown(&mut self, page: Page, cx: &mut Context<Self>) {
        match page {
            Page::Settings => self.settings.shown(),
            Page::Kits => self.kits.shown(cx),
            Page::Home | Page::Ledge => {}
        }
    }

    /// The open notch springs to its page's size when it changes under it: the first file lands,
    /// a kit goes on.
    pub(crate) fn fit_tray(&mut self) {
        if self.mode == Mode::Open {
            self.retarget();
        }
    }
}

/// A notch body the open notch's pages fit in.
fn big((width, height): (f32, f32)) -> bool {
    width > 260.0 && height > 70.0
}

/// The open notch's pages fill a `big` notch while it is open, and while it folds from them unless the
/// peek takes that room itself (a headset's card). A card shrinking to its row never shows them.
fn holds_open(shown: bool, mode: Mode, big: bool, peek_is_big: bool) -> bool {
    big && (mode == Mode::Open || (shown && !(mode == Mode::Peek && peek_is_big)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::spring::{Spring, SpringConfig};

    fn settled_after(delta: f32) -> Duration {
        let mut spring = Spring::new(delta, SpringConfig::FOLD);
        spring.set_target(0.0);
        let frame = 1.0 / 120.0;
        let mut elapsed = 0.0;
        while spring.step(frame) {
            elapsed += frame;
        }
        Duration::from_secs_f32(elapsed)
    }

    #[test]
    fn the_update_restart_waits_for_the_settings_close() {
        let width = settings::WIDTH - Mode::Hidden.size().0;
        let height = Mode::Open.size().1 - Mode::Hidden.size().1;
        let close = settled_after(width).max(settled_after(height));
        assert!(
            UPDATE_CLOSE >= close,
            "{UPDATE_CLOSE:?} is shorter than the close: {close:?}"
        );
    }

    #[test]
    fn the_pages_show_while_open_and_folding_but_never_in_a_card() {
        assert!(holds_open(false, Mode::Open, true, false), "opening");
        assert!(holds_open(true, Mode::Hidden, true, false), "folding away");
        assert!(
            holds_open(true, Mode::Peek, true, false),
            "folding to the peek"
        );
        assert!(!holds_open(true, Mode::Hidden, false, false), "folded");
        assert!(
            !holds_open(true, Mode::Peek, true, true),
            "folding onto a card"
        );
        assert!(!holds_open(false, Mode::Peek, true, true), "the card");
        assert!(
            !holds_open(false, Mode::Peek, true, false),
            "the card shrinking, or a HUD"
        );
    }
}
