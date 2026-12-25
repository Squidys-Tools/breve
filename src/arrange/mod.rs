//! Arranging windows, after Loop on the Mac: while a key is held, a ring opens at the pointer and
//! the place the window in front would go to shows as a pane of glass; letting go puts it there.
//! Nothing takes the focus (but the keyboard, on KDE's Wayland): the keys are read on their way to the app in front (`os::arrange`), and
//! the pointer over a veil that covers the display ([`view`]), up only while the key is held. The
//! rules are `model::arrange`; the kit that turns it on is `kits::arrange`.

mod liquid;
mod paint;
mod view;

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use gpui::{App, Context, Entity, Global, RenderImage, Task, prelude::*};
use image::Frame;

use crate::log;
use crate::log::LogErr;
use crate::os::arrange::{self as native, Front};
use crate::veil::Display;
use model::arrange::{HOLD, Heard, Past, Screen, Session};
use view::View;

/// The accent where the system names none: the Mac's blue.
const BLUE: u32 = 0x0a84ff;
/// The size a program's icon is drawn at in the ring, logical pixels.
const ICON: f32 = 34.0;

/// The kit's gap between windows, logical pixels.
static GAP: AtomicU32 = AtomicU32::new(0);

#[derive(Default)]
struct Arranging {
    hold: Option<Entity<Hold>>,
    past: Past,
}

impl Global for Arranging {}

/// The key is held: what it arranges, and the veils that show it.
struct Hold {
    session: Session,
    displays: Vec<Display>,
    /// Where the pointer was as the key went down, physical pixels: the middle of the ring.
    pointer: (i32, i32),
    accent: u32,
    icon: Option<Arc<RenderImage>>,
    /// The displays with a veil, by their place in `displays`.
    veils: Vec<usize>,
    /// The key was let go: the veils fade out and close.
    over: bool,
    _opening: Task<()>,
}

/// Arrange windows with the key held until the task is dropped and [`stop`] is called.
pub(crate) fn listen(cx: &mut App) -> Task<()> {
    #[cfg(windows)]
    if crate::config::get().arrange.is_some() {
        crate::backdrop::ready_petals();
    }
    let heard = native::heard();
    // KWin would keep the key for a breve that is gone.
    cx.on_app_quit(|_| {
        native::listen(None);
        async {}
    })
    .detach();
    cx.spawn(async move |cx| {
        while let Ok(heard) = heard.recv().await {
            cx.update(|cx| on_heard(heard, cx));
        }
    })
}

/// Leave the window alone, and put the ring away if it is up.
pub(crate) fn stop(cx: &mut App) {
    finish(false, cx);
}

pub(crate) fn set_gap(logical: u32) {
    GAP.store(logical, Ordering::Relaxed);
}

fn gap() -> f32 {
    GAP.load(Ordering::Relaxed) as f32
}

/// Whether the ring is up: a flick of the pointer to the top edge is then meant for it.
pub(crate) fn is_up(cx: &App) -> bool {
    (cx.try_global::<Arranging>())
        .and_then(|arranging| arranging.hold.as_ref())
        .is_some_and(|hold| !hold.read(cx).veils.is_empty())
}

fn on_heard(heard: Heard, cx: &mut App) {
    match heard {
        Heard::Held => begin(cx),
        Heard::Pick(slot) => change(cx, |session, _| session.pick(slot)),
        Heard::Restore => change(cx, |session, past| session.restore(past)),
        Heard::Screen { back } => change(cx, |session, _| session.next_screen(back)),
        Heard::Commit => finish(true, cx),
        Heard::Cancel => finish(false, cx),
    }
}

fn begin(cx: &mut App) {
    finish(false, cx);
    let Some(front) = native::front() else {
        return;
    };
    let displays = native::displays(cx);
    let screens = (displays.iter())
        .map(|&(_, area, scale)| Screen {
            area,
            work: native::work_area(area),
            scale,
        })
        .collect();
    let frame = front.window.frame;
    let middle = (
        (frame.left + frame.right) / 2,
        (frame.top + frame.bottom) / 2,
    );
    let pointer = native::pointer().unwrap_or(middle);
    let Some(session) = Session::new(front.window, screens, pointer, gap()) else {
        return;
    };
    let hold = cx.new(|cx| {
        // Opened later than the key goes down, so a tap or a quick chord flashes nothing.
        let opening = cx.spawn(async move |hold, cx| {
            cx.background_executor().timer(HOLD).await;
            hold.update(cx, |hold: &mut Hold, cx| hold.open(front, cx))
                .log_err();
        });
        Hold {
            session,
            displays,
            pointer,
            accent: native::accent().unwrap_or(BLUE),
            icon: None,
            veils: Vec::new(),
            over: false,
            _opening: opening,
        }
    });
    cx.default_global::<Arranging>().hold = Some(hold);
}

/// Change what is picked, by `pick`.
fn change(cx: &mut App, pick: impl FnOnce(&mut Session, &Past)) {
    let arranging = cx.default_global::<Arranging>();
    let Some(hold) = arranging.hold.clone() else {
        return;
    };
    let past = arranging.past.clone();
    hold.update(cx, |hold, cx| {
        pick(&mut hold.session, &past);
        hold.changed(cx);
    });
}

/// The key was let go, or the hold called off: put the window where it was picked to go, if
/// `commit`, and let the veils fade.
fn finish(commit: bool, cx: &mut App) {
    let Some(hold) = cx.default_global::<Arranging>().hold.take() else {
        return;
    };
    let picked = hold.update(cx, |hold, cx| {
        hold.over = true;
        cx.notify();
        let session = &hold.session;
        (session.placement()).map(|to| (*session.window(), to, session.restores()))
    });
    let Some((window, to, restores)) = picked.filter(|_| commit) else {
        return;
    };
    log(&format!("arrange: {to:?}"));
    native::place(window.id, to);
    let past = &mut cx.default_global::<Arranging>().past;
    if restores {
        past.forget(&window);
    } else {
        past.arranged(&window, to.rect());
    }
}

impl Hold {
    /// The key has been held long enough to mean it: show the ring.
    fn open(&mut self, front: Front, cx: &mut Context<Self>) {
        if self.over || !native::sees_through() {
            return;
        }
        let (_, screen) = self.session.ring_screen();
        self.veil(self.session.ring_screen().0, cx);
        self.load_icon(front, (ICON * screen.scale).round() as i32, cx);
        self.changed(cx);
    }

    /// Catch up with the pointer, which may have moved before there was a veil to see it.
    fn catch_up(&mut self, cx: &mut Context<Self>) {
        let scale = self.session.ring_screen().1.scale;
        if let Some(now) = native::pointer() {
            let off = |now: i32, then: i32| (now - then) as f32 / scale;
            let offset = (off(now.0, self.pointer.0), off(now.1, self.pointer.1));
            self.pointed(offset, cx);
        }
    }

    /// Something else is picked: show it, on whichever display it is.
    fn changed(&mut self, cx: &mut Context<Self>) {
        // Before the ring is up, nothing shows.
        if !self.veils.is_empty() && self.session.placement().is_some() {
            self.veil(self.session.target_screen().0, cx);
        }
        cx.notify();
    }

    /// The pointer is `offset` (logical pixels) from the middle of the ring.
    fn pointed(&mut self, offset: (f32, f32), cx: &mut Context<Self>) {
        if !self.over && self.session.point(offset) {
            self.changed(cx);
        }
    }

    fn clicked(&mut self, cx: &mut Context<Self>) {
        if !self.over {
            self.session.step();
            self.changed(cx);
        }
    }

    /// Put a veil over display `at`, if it has none.
    fn veil(&mut self, at: usize, cx: &mut Context<Self>) {
        if self.veils.contains(&at) {
            return;
        }
        self.veils.push(at);
        let (hold, display) = (cx.entity(), self.displays[at]);
        // Out of this update, which the veil's view reads.
        cx.defer(move |cx| {
            let opening = crate::veil::open(cx, display, false, move |window, cx| {
                View::new(hold, at, display, window, cx)
            });
            cx.spawn(async move |_| opening.await.log_err()).detach();
        });
    }

    fn load_icon(&self, front: Front, size: i32, cx: &mut Context<Self>) {
        let read = cx.background_spawn(async move {
            native::icon(&front, size)
                .map(|pixels| Arc::new(RenderImage::new(vec![Frame::new(pixels)])))
        });
        cx.spawn(async move |hold, cx| {
            let icon = read.await;
            hold.update(cx, |hold, cx| {
                hold.icon = icon;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
