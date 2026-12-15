//! A video behind the lock screen, on the locker's side: one player for every screen that wants
//! frames of the same size, held still while nobody touches the lock screen.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tiny_skia::Pixmap;

use super::Locker;
use super::background::Loaded;
use super::surface::pixels;
use super::video::{self, Clip};

/// One FFmpeg process, and the latest frame it made.
pub(super) struct Player {
    size: (u32, u32),
    /// Set to end the process; `None` while none runs.
    stop: Option<Arc<AtomicBool>>,
    pub(super) frame: Option<Pixmap>,
}

impl Locker {
    /// A key or the pointer: the video plays again if it had been held.
    pub(super) fn touched(&mut self) {
        self.last_touch = Instant::now();
        if self.held {
            self.held = false;
            self.start_videos();
        }
    }

    /// When the video is next to be held, if it plays now.
    pub(super) fn hold_due(&self) -> Option<Instant> {
        let playing = matches!(self.loaded, Loaded::Video(..)) && !self.held;
        (playing && self.look.pause > 0)
            .then(|| self.last_touch + Duration::from_secs(u64::from(self.look.pause) * 60))
    }

    /// Stops the players once nobody has touched the lock screen for the chosen time. The last
    /// frame stays up; a touch starts them again.
    pub(super) fn hold_videos(&mut self, now: Instant) {
        if self.hold_due().is_none_or(|due| now < due) {
            return;
        }
        self.held = true;
        for player in &mut self.players {
            if let Some(stop) = player.stop.take() {
                stop.store(true, Ordering::Relaxed);
            }
        }
    }

    /// A player's frame: kept, and shown on the screens it is for.
    pub(super) fn on_frame(&mut self, player: usize, frame: Pixmap) {
        let Some(slot) = self.players.get_mut(player) else {
            return;
        };
        slot.frame = Some(frame);
        self.draw(Some(player));
    }

    /// Gives each configured screen a player, and starts the ones that aren't running.
    pub(super) fn start_videos(&mut self) {
        let Loaded::Video(video, ffmpeg) = &self.loaded else {
            return;
        };
        if self.held {
            return;
        }
        for index in 0..self.screens.len() {
            if !self.screens[index].configured
                || self.screen_player.get(index).is_some_and(Option::is_some)
            {
                continue;
            }
            let (width, height, _) = pixels(&self.output_state, &self.screens[index]);
            let size = video::frame_size(width, height);
            let player = match self.players.iter().position(|player| player.size == size) {
                Some(player) => player,
                None => {
                    self.players.push(Player {
                        size,
                        stop: None,
                        frame: None,
                    });
                    self.players.len() - 1
                }
            };
            if self.screen_player.len() <= index {
                self.screen_player.resize(index + 1, None);
            }
            self.screen_player[index] = Some(player);
        }
        let clip = Clip {
            ffmpeg,
            video,
            rate: self.look.rate,
            veil: self.look.veil(),
        };
        for (index, player) in self.players.iter_mut().enumerate() {
            if player.stop.is_some() {
                continue;
            }
            match video::play(&clip, index, player.size, self.frames_in.clone()) {
                Ok(stop) => player.stop = Some(stop),
                Err(err) => eprintln!("breve: no video on the lock screen: {err}"),
            }
        }
    }
}
