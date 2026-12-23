//! The sound switcher: the volume's drop says which output plays and opens into the list of them,
//! to pick another. The same list opens under the player on Home, and a shortcut steps through it:
//! hold its modifiers and tap, and letting go picks. The rules are in `model::outputs`; the outputs
//! come from `os::outputs`' thread.

use std::time::Duration;

use gpui::{App, Context, Entity, ScrollHandle, point, px};

use super::{Effect, LINGER, State, volume_hud};
use crate::frame::Mode;
use crate::island::PEEK_LINGER;
use crate::kit_shortcut::KitShortcut;
use crate::os::hotkey::{self, Slot};
use crate::os::outputs::{self, Heard};
use crate::{Island, config, log};
use model::hotkey::{Mods, SOUND_DEFAULT};
use model::hud::Hud;
use model::outputs::Outputs;
use model::spring::{Spring, SpringConfig};

pub(crate) static SHORTCUT: KitShortcut =
    KitShortcut::new(Slot::Sound, "SoundShortcut", SOUND_DEFAULT, || {
        SHORTCUT.press()
    });

pub(super) const ROW: f32 = 36.0;
/// More rows than this scroll, and the half one says so.
const MOST_ROWS: f32 = 5.5;
/// Between the line and the first row, and under the last.
pub(super) const TOP: f32 = 4.0;
pub(super) const BOTTOM: f32 = 8.0;

/// How long the mark is seen on what was picked before the list closes.
const PICKED: Duration = Duration::from_millis(260);
/// How often a held shortcut is looked at, while its list is open.
const HELD: Duration = Duration::from_millis(30);
/// Where nothing says when the keys are let go, a pause picks.
const PAUSE: Duration = Duration::from_millis(750);

/// Where the list is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    /// Under the volume's line, in the dropped notch.
    Drop,
    /// Under the player, in the open one.
    Home,
}

/// How a tap picks what it stops on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tap {
    /// When these are let go.
    Held(Mods),
    /// After a pause: a command, which no key is held for.
    Paused,
}

pub(super) struct Switcher {
    pub(super) outputs: Outputs,
    open: Option<Place>,
    /// Where it was opened last: its rows stay while the notch closes over them.
    drawn: Option<Place>,
    /// The row the mark is on, and where it is on its way there, in rows.
    marked: usize,
    pub(super) mark: Spring,
    /// The shortcut opened it, and its next tap goes on from the mark.
    tapping: bool,
    /// The volume last heard, and whether it is muted.
    level: (f32, bool),
    /// Bumped by whatever outdates a pick on its way.
    generation: u64,
    pub(super) scroll: ScrollHandle,
}

impl Default for Switcher {
    fn default() -> Self {
        Self {
            outputs: Outputs::default(),
            open: None,
            drawn: None,
            marked: 0,
            mark: Spring::new(0.0, SpringConfig::ISLAND),
            tapping: false,
            level: (0.0, false),
            generation: 0,
            scroll: ScrollHandle::new(),
        }
    }
}

/// Start listing the outputs, and listening to the shortcut.
pub(super) fn start(cx: &mut App, island: &Entity<Island>) {
    let (heard, events) = async_channel::unbounded();
    outputs::watch(move |event| {
        // The app is quitting if nobody listens any more.
        heard.try_send(event).ok();
    });
    crate::app::forward(cx, island, events, |island, event, cx| {
        island.update_hud(cx, |hud, _, _| hud.hear(event));
    });
    let on = super::takes_volume_keys();
    island.update(cx, |island, cx| {
        island.update_hud(cx, |hud, _, cx| hud.listen(on, cx));
    });
}

impl Switcher {
    pub(super) fn is_open(&self, place: Place) -> bool {
        self.open == Some(place)
    }

    /// The list was opened at `place` since the notch last came there.
    pub(super) fn grew(&self, place: Place) -> bool {
        self.drawn == Some(place)
    }

    pub(super) fn rows(&self) -> f32 {
        ROW * (self.outputs.list().len() as f32).min(MOST_ROWS)
    }

    /// What the list adds to the notch's height at `place` while it is open there.
    pub(super) fn height(&self, place: Place) -> f32 {
        match self.is_open(place) {
            true => self.full_height(),
            false => 0.0,
        }
    }

    pub(super) fn full_height(&self) -> f32 {
        TOP + self.rows() + if self.scrolls() { 0.0 } else { BOTTOM }
    }

    pub(super) fn scrolls(&self) -> bool {
        self.outputs.list().len() as f32 > MOST_ROWS
    }

    pub(super) fn step(&mut self, dt: f32) -> bool {
        self.mark.step(dt)
    }

    /// The notch no longer shows `place`.
    pub(super) fn put_away(&mut self, place: Place) {
        if self.drawn == Some(place) {
            self.open = None;
            self.drawn = None;
            self.tapping = false;
            self.generation += 1;
        }
    }

    /// The volume is at `level`. Whether that is only the switch just made, already on screen.
    pub(super) fn heard(&mut self, level: (f32, bool), shown: Option<Hud>) -> bool {
        self.level = level;
        match shown {
            Some(Hud::Output { level: at, muted }) => {
                (at - level.0).abs() < 0.005 && muted == level.1
            }
            Some(
                Hud::Volume { .. }
                | Hud::Brightness(_)
                | Hud::Battery(_)
                | Hud::Update(_)
                | Hud::UpdateCheck(_)
                | Hud::Welcome
                | Hud::Lock(_)
                | Hud::ArchiveFailed(_),
            )
            | None => false,
        }
    }

    fn open(&mut self, place: Place) {
        self.open = Some(place);
        self.drawn = Some(place);
        self.generation += 1;
        self.marked = self.outputs.playing().unwrap_or(0);
        self.mark = Spring::new(self.marked as f32, SpringConfig::ISLAND);
        self.reveal();
    }

    fn close(&mut self) {
        self.open = None;
        self.tapping = false;
        self.generation += 1;
    }

    fn go_to(&mut self, at: usize) {
        self.marked = at;
        self.mark.set_target(at as f32);
        self.reveal();
    }

    /// Scroll the marked row into sight.
    fn reveal(&self) {
        let top = self.marked as f32 * ROW;
        let least = (top + ROW - MOST_ROWS.floor() * ROW).max(0.0);
        let now = -f32::from(self.scroll.offset().y);
        let y = now.clamp(least.min(top), top);
        self.scroll.set_offset(point(px(0.0), px(-y)));
    }
}

impl State {
    pub(super) fn hear(&mut self, heard: Heard) -> Option<Effect> {
        match heard {
            Heard::Listed(list, playing) => {
                log(&format!("outputs {list:?} playing {playing:?}"));
                if !self.switcher.outputs.set(list, playing) {
                    return None;
                }
                // Rows came or went under the mark.
                if self.switcher.open.is_some() && !self.switcher.tapping {
                    let playing = self.switcher.outputs.playing().unwrap_or(0);
                    self.switcher.go_to(playing);
                }
            }
            Heard::Level { level, muted } => {
                self.switcher.level = (level, muted);
                match self.shown {
                    Some(Hud::Volume { .. }) => self.shown = Some(volume_hud((level, muted))),
                    Some(Hud::Output { .. }) => self.shown = Some(Hud::Output { level, muted }),
                    Some(
                        Hud::Brightness(_)
                        | Hud::Battery(_)
                        | Hud::Update(_)
                        | Hud::UpdateCheck(_)
                        | Hud::Welcome
                        | Hud::Lock(_)
                        | Hud::ArchiveFailed(_),
                    )
                    | None => return None,
                }
            }
        }
        Some(Effect::Refit)
    }

    /// The shortcut is the volume HUD's: on while that is.
    pub(crate) fn listen(&mut self, on: bool, cx: &mut Context<Island>) -> Option<Effect> {
        if !on || config::get().no_keys {
            SHORTCUT.deactivate();
            return None;
        }
        let presses = SHORTCUT.activate();
        cx.spawn(async move |this, cx| {
            while presses.recv().await.is_ok() {
                let tapped = this.update(cx, |island, cx| {
                    let tap = Tap::Held(SHORTCUT.get().mods);
                    island.update_hud(cx, |hud, mode, cx| hud.tap(tap, mode, cx));
                });
                if tapped.is_err() {
                    return;
                }
            }
        })
        .detach();
        None
    }

    /// Whether `hud`'s line opens the list: it is the volume's, and there is another output.
    pub(super) fn opens_list(&self, hud: Hud) -> bool {
        match hud {
            Hud::Volume { .. } | Hud::Output { .. } => {
                self.switcher.outputs.is_choice() || self.switcher.grew(Place::Drop)
            }
            Hud::Brightness(_)
            | Hud::Battery(_)
            | Hud::Update(_)
            | Hud::UpdateCheck(_)
            | Hud::Welcome
            | Hud::Lock(_)
            | Hud::ArchiveFailed(_) => false,
        }
    }

    /// A click on the volume's line, or on Home's button, opens the list there or closes it.
    pub(super) fn toggle(&mut self, place: Place, cx: &mut Context<Island>) -> Option<Effect> {
        if self.switcher.is_open(place) {
            self.switcher.close();
        } else {
            self.switcher.open(place);
        }
        if place == Place::Drop {
            // It stays while the cursor is on it.
            self.book(PEEK_LINGER, cx);
        }
        Some(Effect::Refit)
    }

    /// The shortcut or its command: open the list on the output that played last, or go on to the
    /// next one.
    pub(crate) fn tap(&mut self, tap: Tap, mode: Mode, cx: &mut Context<Island>) -> Option<Effect> {
        let place = match mode {
            Mode::Open => Place::Home,
            Mode::Hidden | Mode::Peek => Place::Drop,
        };
        if !self.switcher.outputs.is_choice() {
            self.switcher.outputs.playing()?;
            return self.show_output(cx);
        }
        let open = self.switcher.is_open(place) && !(self.over && place == Place::Drop);
        let from = (open && self.switcher.tapping).then_some(self.switcher.marked);
        let to = self.switcher.outputs.tapped(from);
        if !open {
            self.switcher.open(place);
            outputs::ask_level();
        }
        self.switcher.tapping = true;
        self.switcher.go_to(to);
        self.wait_for_pick(tap, cx);
        if place == Place::Home {
            return Some(Effect::ShowHome);
        }
        self.shown = Some(volume_hud(self.switcher.level));
        self.over = false;
        // It goes when the pick is made, not on a timer of its own.
        self.generation += 1;
        Some(Effect::Shown)
    }

    fn wait_for_pick(&mut self, tap: Tap, cx: &mut Context<Island>) {
        let after = match tap {
            Tap::Paused => PAUSE,
            Tap::Held(mods) => match hotkey::held(mods) {
                Some(true) => HELD,
                Some(false) => return self.pick(self.switcher.marked, cx),
                None => PAUSE,
            },
        };
        self.later(after, cx, move |hud, cx| {
            match tap {
                Tap::Held(mods) if hotkey::held(mods) == Some(true) => hud.wait_for_pick(tap, cx),
                Tap::Held(_) | Tap::Paused => hud.pick(hud.switcher.marked, cx),
            }
            None
        });
    }

    /// Play the output at `at`; the list closes once the mark is seen on it.
    pub(super) fn pick(&mut self, at: usize, cx: &mut Context<Island>) {
        if self.switcher.outputs.playing() != Some(at)
            && let Some(id) = self.switcher.outputs.play(at)
        {
            log(&format!("output {id}"));
            outputs::play(id);
        }
        self.switcher.go_to(at);
        if self.switcher.is_open(Place::Drop) {
            self.generation += 1;
        }
        self.later(PICKED, cx, |hud, cx| {
            let dropped = hud.switcher.is_open(Place::Drop);
            hud.switcher.close();
            match dropped {
                true => hud.show_output(cx),
                false => Some(Effect::Refit),
            }
        });
    }

    /// The line of the output now playing, for as long as any HUD.
    fn show_output(&mut self, cx: &mut Context<Island>) -> Option<Effect> {
        let (level, muted) = self.switcher.level;
        self.shown = Some(Hud::Output { level, muted });
        self.over = false;
        self.book(LINGER, cx);
        Some(Effect::Shown)
    }

    /// Run `then` after `after`, unless the list was opened, closed or picked from since.
    fn later(
        &mut self,
        after: Duration,
        cx: &mut Context<Island>,
        then: impl FnOnce(&mut State, &mut Context<Island>) -> Option<Effect> + 'static,
    ) {
        self.switcher.generation += 1;
        let generation = self.switcher.generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(after).await;
            this.update(cx, |island, cx| {
                island.update_hud(cx, |hud, _, cx| {
                    (hud.switcher.generation == generation)
                        .then(|| then(hud, cx))
                        .flatten()
                });
            })
            .ok();
        })
        .detach();
    }

    /// Home came on screen anew: the list is closed there.
    pub(crate) fn home_opened(&mut self) {
        self.switcher.put_away(Place::Home);
    }

    /// What the list adds to Home's height.
    pub(crate) fn home_height(&self) -> f32 {
        self.switcher.height(Place::Home)
    }
}
