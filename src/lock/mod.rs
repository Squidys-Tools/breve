//! The lock screen, `breve --lock`: breve takes the session over itself (ext-session-lock) and
//! shows the clock and what is playing until the user's password is typed.
//!
//! Wayland shows nothing but the locker's own surfaces while a session is locked, so an overlay of
//! a running breve could never sit over someone else's lock screen; breve has to be the lock
//! screen. It runs only while locked, as a process of its own on a connection of its own, and draws
//! in software, so no GPU or GPUI is woken for it. If it dies the session stays locked, as the
//! protocol demands; another locker can then take over.

mod auth;
mod background;
mod choose;
mod draw;
mod handlers;
mod shapes;
mod surface;
mod text;
mod trigger;
mod video;

use std::time::{Duration, Instant, SystemTime};

use smithay_client_toolkit::compositor::CompositorState;
use smithay_client_toolkit::output::OutputState;
use smithay_client_toolkit::reexports::calloop::channel::{self, Event as ChannelEvent};
use smithay_client_toolkit::reexports::calloop::{EventLoop, LoopHandle};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::registry::RegistryState;
use smithay_client_toolkit::seat::SeatState;
use smithay_client_toolkit::session_lock::{SessionLock, SessionLockState, SessionLockSurface};
use smithay_client_toolkit::shm::{Shm, slot::SlotPool};
use wayland_client::Connection;
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_keyboard, wl_output, wl_pointer};

use self::background::{Behind, Loaded};
use self::draw::{Field, Painter, Scene, whole_seconds};
use self::shapes::Cover;
use self::surface::{cover_plain, pixels, present};
use crate::now_playing::art::ArtSizes;
use crate::now_playing::session::{self, Button, Update};
use crate::os::clock;
use model::lock::{self, Effect, Key, Prompt};
use model::lock_background::Background;
use model::lock_layout::{self, Layout};
use model::media::{Event, NowPlaying};

pub(crate) use self::choose::run as choose_background;
pub(crate) use self::trigger::{is_enabled, listen_if_enabled, set_enabled, start};

/// The player's art, as the card and the backdrop use it: the card's square and the larger
/// cover that is blurred behind.
const ART_SIZES: ArtSizes = ArtSizes {
    art: 184,
    cover: 640,
};

/// Runs the lock screen until the user unlocks, and gives the process's exit code: 0 once
/// unlocked, 1 if the session couldn't be locked.
pub(crate) fn run() -> i32 {
    match lock_session() {
        Ok(code) => code,
        Err(message) => {
            eprintln!("breve: {message}");
            1
        }
    }
}

struct Screen {
    surface: SessionLockSurface,
    output: wl_output::WlOutput,
    size: (u32, u32),
    configured: bool,
}

struct Locker {
    loop_handle: LoopHandle<'static, Locker>,
    conn: Connection,
    registry_state: RegistryState,
    output_state: OutputState,
    compositor_state: CompositorState,
    seat_state: SeatState,
    shm: Shm,
    session_lock: Option<SessionLock>,
    pool: SlotPool,
    screens: Vec<Screen>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    /// Where the pointer is, in the logical pixels of the screen it is on.
    pointer_at: Option<(usize, f32, f32)>,
    hover: Option<lock_layout::Button>,
    /// Set once the compositor says the session is locked.
    locked: bool,
    /// Made after the first plain frame, so the screen is covered before fonts are looked for.
    painter: Option<Painter>,
    prompt: Prompt,
    media: NowPlaying,
    cover: Option<(u64, Cover)>,
    accent: Option<[u8; 3]>,
    covers_made: u64,
    background: Background,
    /// What `background` became; the cover until the screens are covered and it is read.
    loaded: Loaded,
    /// A video's latest frame for each screen, and whether that screen's video has been started.
    frames: Vec<Option<tiny_skia::Pixmap>>,
    playing: Vec<bool>,
    frames_in: channel::SyncSender<(usize, tiny_skia::Pixmap)>,
    verdicts: channel::Sender<bool>,
    /// When the picture next changes by itself: the clock's minute, the player's second.
    redraw_due: Option<Instant>,
    exit: Option<i32>,
}

fn lock_session() -> Result<i32, String> {
    let conn = Connection::connect_to_env()
        .map_err(|err| format!("the lock screen needs a Wayland session: {err}"))?;
    let (globals, queue) = registry_queue_init::<Locker>(&conn)
        .map_err(|err| format!("no Wayland registry: {err}"))?;
    let qh = queue.handle();
    let mut event_loop: EventLoop<Locker> =
        EventLoop::try_new().map_err(|err| format!("no event loop: {err}"))?;

    let session_lock_state = SessionLockState::new(&globals, &qh);
    // Locks before anything else is made: nothing a locker does should come first.
    let session_lock = session_lock_state.lock(&qh).map_err(|_| {
        "this compositor can't hand the screen to a locker (it lacks ext-session-lock-v1)"
            .to_owned()
    })?;
    let shm = Shm::bind(&globals, &qh).map_err(|err| format!("no shared memory: {err}"))?;
    let pool = SlotPool::new(4096, &shm).map_err(|err| format!("no shared memory: {err}"))?;
    let (verdicts, verdicts_in) = channel::channel();
    let (frames_in, frames_out) = channel::sync_channel(2);
    let mut locker = Locker {
        loop_handle: event_loop.handle(),
        conn: conn.clone(),
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        compositor_state: CompositorState::bind(&globals, &qh)
            .map_err(|err| format!("no compositor: {err}"))?,
        seat_state: SeatState::new(&globals, &qh),
        shm,
        session_lock: Some(session_lock),
        pool,
        screens: Vec::new(),
        keyboard: None,
        pointer: None,
        pointer_at: None,
        hover: None,
        locked: false,
        painter: None,
        prompt: Prompt::new(),
        media: NowPlaying::default(),
        cover: None,
        accent: None,
        covers_made: 0,
        background: choose::saved(),
        loaded: Loaded::Cover,
        frames: Vec::new(),
        playing: Vec::new(),
        frames_in,
        verdicts,
        redraw_due: None,
        exit: None,
    };
    event_loop
        .handle()
        .insert_source(verdicts_in, |event, (), locker| {
            if let ChannelEvent::Msg(accepted) = event {
                locker.verdict(accepted);
            }
        })
        .map_err(|err| format!("no event loop: {err}"))?;
    event_loop
        .handle()
        .insert_source(frames_out, |event, (), locker| {
            if let ChannelEvent::Msg((screen, frame)) = event {
                locker.on_frame(screen, frame);
            }
        })
        .map_err(|err| format!("no event loop: {err}"))?;
    WaylandSource::new(conn, queue)
        .insert(event_loop.handle())
        .map_err(|err| format!("no event loop: {err}"))?;

    while locker.exit.is_none() {
        let wait = locker.wait(Instant::now());
        event_loop
            .dispatch(wait, &mut locker)
            .map_err(|err| format!("lost the compositor: {err}"))?;
        locker.step();
    }
    Ok(locker.exit.unwrap_or(1))
}

impl Locker {
    /// How long to sleep: until the prompt or the picture next changes by itself, at most.
    fn wait(&self, now: Instant) -> Option<Duration> {
        [self.prompt.deadline(), self.redraw_due]
            .into_iter()
            .flatten()
            .map(|due| due.saturating_duration_since(now))
            .min()
    }

    /// After each wake: start what waited for the lock, then redraw what time changed.
    fn step(&mut self) {
        let now = Instant::now();
        if self.locked && self.painter.is_none() {
            self.painter = Some(Painter::new());
            self.loaded = Loaded::from(&self.background);
            self.start_media();
            self.redraw();
        }
        let mut changed = self.prompt.tick(now) == Effect::Redraw;
        if self.redraw_due.is_some_and(|due| now >= due) {
            changed = true;
        }
        if changed {
            self.redraw();
        }
    }

    fn start_media(&mut self) {
        if crate::config::get().no_media {
            return;
        }
        let updates = session::spawn(ART_SIZES);
        let (tx, rx) = channel::channel::<Update>();
        let forwarded = std::thread::Builder::new()
            .name("breve-lock-media".into())
            .spawn(move || {
                while let Ok(update) = updates.recv_blocking() {
                    if tx.send(update).is_err() {
                        break;
                    }
                }
            });
        if let Err(err) = forwarded {
            eprintln!("breve: no media on the lock screen: {err}");
            return;
        }
        let inserted = self.loop_handle.insert_source(rx, |event, (), locker| {
            if let ChannelEvent::Msg(update) = event {
                locker.on_media(update);
            }
        });
        if let Err(err) = inserted {
            eprintln!("breve: no media on the lock screen: {err}");
        }
    }

    fn on_media(&mut self, update: Update) {
        if let Some(art) = &update.art {
            self.covers_made += 1;
            let cover = &art.cover;
            let size = cover.size(0);
            self.cover = cover
                .as_bytes(0)
                .and_then(|bytes| {
                    Cover::from_bgra(bytes, size.width.0 as u32, size.height.0 as u32)
                })
                .map(|made| (self.covers_made, made));
            self.accent = art.accent;
        }
        if matches!(update.event, Event::Gone) {
            self.cover = None;
            self.accent = None;
        }
        if self.media.apply(update.event) || update.art.is_some() {
            self.redraw();
        }
    }

    fn on_key(&mut self, key: Key) {
        let effect = self.prompt.key(key, Instant::now());
        self.apply(effect);
    }

    fn apply(&mut self, effect: Effect) {
        match effect {
            Effect::Nothing => {}
            Effect::Redraw => self.redraw(),
            Effect::Check(password) => {
                self.redraw();
                let verdicts = self.verdicts.clone();
                let started = std::thread::Builder::new()
                    .name("breve-lock-pam".into())
                    .spawn(move || {
                        if verdicts.send(auth::check(password)).is_err() {
                            eprintln!("breve: the lock screen closed before PAM answered");
                        }
                    });
                if let Err(err) = started {
                    eprintln!("breve: could not start the password check: {err}");
                    self.verdict(false);
                }
            }
        }
    }

    fn verdict(&mut self, accepted: bool) {
        self.prompt.verdict(accepted, Instant::now());
        if !accepted {
            self.redraw();
            return;
        }
        if let Some(lock) = self.session_lock.take() {
            lock.unlock();
        }
        // The compositor must have the unlock before this process goes, or it keeps the lock.
        if let Err(err) = self.conn.roundtrip() {
            eprintln!("breve: the unlock may not have reached the compositor: {err}");
        }
        self.exit = Some(0);
    }

    fn press(&mut self, button: lock_layout::Button) {
        session::press(match button {
            lock_layout::Button::Previous => Button::Previous,
            lock_layout::Button::PlayPause => Button::PlayPause,
            lock_layout::Button::Next => Button::Next,
        });
    }

    /// Draws every screen as it is now.
    fn redraw(&mut self) {
        self.draw(None);
    }

    /// A video's frame for `screen`: kept, and shown at once.
    fn on_frame(&mut self, screen: usize, frame: tiny_skia::Pixmap) {
        if self.frames.len() <= screen {
            self.frames.resize_with(screen + 1, || None);
        }
        self.frames[screen] = Some(frame);
        self.draw(Some(screen));
    }

    /// Starts a screen's video if it has none yet.
    fn start_videos(&mut self) {
        let Loaded::Video(video, ffmpeg) = &self.loaded else {
            return;
        };
        let veil = self.background.veil();
        for index in 0..self.screens.len() {
            if self.playing.get(index).copied().unwrap_or(false) || !self.screens[index].configured
            {
                continue;
            }
            let (width, height, _) = pixels(&self.output_state, &self.screens[index]);
            if self.playing.len() <= index {
                self.playing.resize(index + 1, false);
            }
            self.playing[index] = true;
            let size = video::frame_size(width, height);
            if let Err(err) = video::play(ffmpeg, video, index, size, veil, self.frames_in.clone())
            {
                eprintln!("breve: no video on the lock screen: {err}");
            }
        }
    }

    /// Draws one screen, or all of them for `None`.
    fn draw(&mut self, only: Option<usize>) {
        self.start_videos();
        let Some(painter) = self.painter.as_mut() else {
            return;
        };
        let now = SystemTime::now();
        let local = clock::local(now);
        let (time, date) = match &local {
            Some(at) => (
                lock::time_line(at.hour, at.minute),
                lock::date_line(model::calendar::Date::new(
                    i32::from(at.year),
                    at.month,
                    at.day,
                )),
            ),
            None => (String::new(), String::new()),
        };
        let instant = Instant::now();
        let progress = self.media.progress(instant);
        let card = self.media.card();
        let wait = match self.prompt.phase() {
            lock::Phase::Refused { until } => self
                .prompt
                .lockout_left(instant)
                .map(|_| until.saturating_duration_since(instant)),
            lock::Phase::Resting | lock::Phase::Typing | lock::Phase::Checking => None,
        };
        let cover_id = self.cover.as_ref().map_or(0, |(id, _)| *id);
        let mut due = local.as_ref().map(|at| {
            instant + Duration::from_secs(u64::from(60 - at.second)) + Duration::from_millis(30)
        });
        if card.is_some_and(|card| card.playing)
            && let Some(progress) = progress
        {
            let next = instant + progress.until_next_second();
            due = Some(due.map_or(next, |due| due.min(next)));
        }
        self.redraw_due = due;

        for (index, screen) in self.screens.iter().enumerate() {
            if !screen.configured || only.is_some_and(|only| only != index) {
                continue;
            }
            let (width, height, scale) = pixels(&self.output_state, screen);
            let veil = self.background.veil();
            let (behind, behind_id, veil) = match &self.loaded {
                Loaded::Cover => match &self.cover {
                    Some((id, cover)) => (Behind::Cover(cover), *id, veil),
                    None => (Behind::Plain, 0, 0),
                },
                Loaded::Gradient(corners) => (Behind::Gradient(*corners), u64::MAX, veil),
                Loaded::Photo(image) => (Behind::Photo(image), u64::MAX, veil),
                Loaded::Video(..) => match self.frames.get(index).and_then(Option::as_ref) {
                    Some(frame) => (Behind::Frame(frame), 0, veil),
                    None => (Behind::Plain, 0, 0),
                },
            };
            let scene = Scene {
                width,
                height,
                scale,
                time: &time,
                date: &date,
                card,
                progress,
                cover: self.cover.as_ref().map(|(_, cover)| cover),
                behind,
                behind_id,
                veil,
                accent: self.accent,
                hover: self
                    .hover
                    .filter(|_| self.pointer_at.is_some_and(|(at, _, _)| at == index)),
                field: Field {
                    phase: self.prompt.phase(),
                    dots: self.prompt.dots(),
                    wait: wait.map(whole_seconds),
                },
                hint: "Press any key to unlock",
            };
            let Some(layers) = painter.paint(&scene, cover_id, index) else {
                continue;
            };
            present(&mut self.pool, &screen.surface, &layers, scale as i32);
        }
    }

    /// Finds the button under the pointer, and says whether it changed.
    fn hover_changed(&mut self) -> bool {
        let Some((index, x, y)) = self.pointer_at else {
            return std::mem::take(&mut self.hover).is_some();
        };
        let Some(screen) = self.screens.get(index) else {
            return false;
        };
        let layout = Layout::new(screen.size.0 as f32, screen.size.1 as f32);
        let over = self.media.card().and_then(|_| layout.button_at(x, y));
        std::mem::replace(&mut self.hover, over) != over
    }
}
