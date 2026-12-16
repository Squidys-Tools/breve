//! The island: the one GPUI view, its modes and springs, the ledge it holds, and the policy that
//! decides what it shows. Features keep their own state and rendering; they reach the island
//! through its entry points (`update_kits`, `update_media`, `update_hud`,
//! `update_glances`, `update_settings`) and the effects those apply.

pub(crate) mod chip;
mod ledge_keeping;
mod open_view;
pub(crate) mod pager;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::os::HWND;
use gpui::{
    ClickEvent, Context, Entity, ExternalPaths, MouseButton, MouseDownEvent, Pixels, Point,
    RenderImage, Window, div, prelude::*, rgb,
};

use crate::frame::{self, Frame, Mode};
use crate::log::log;
use crate::os::{DropEvent, HookEvent};
use crate::{config, glance, hud, kits, now_playing, os, settings, stash, state, tray};
use model::ledge::Ledge;
use model::open_cause::{HeldDrag, OpenCause};
use model::spring::{Spring, SpringConfig, stretched};

/// How long the cursor rests on the top edge before the notch comes down.
const REVEAL_AFTER: Duration = Duration::from_millis(150);
/// How long a notch that peeked down stays once the cursor has left it.
pub(crate) const PEEK_LINGER: Duration = Duration::from_millis(400);
pub(crate) const COLLAPSE_AFTER_RELEASE: Duration = Duration::from_millis(1200);
/// How long the open notch stays once the cursor has left it.
pub(crate) const COLLAPSE_AFTER_LEAVE: Duration = Duration::from_millis(1500);

pub(crate) struct Island {
    pub(crate) mode: Mode,
    /// What the island folds back to.
    pub(crate) rest: Mode,
    /// The cursor is on the top edge above the notch, as last reported by the hook.
    pub(crate) at_edge: bool,
    pub(crate) width: Spring,
    pub(crate) height: Spring,
    pub(crate) last_frame: Option<Instant>,
    pub(crate) ledge: Ledge,
    pub(crate) hwnd: Option<HWND>,
    pub(crate) scale: f32,
    pub(crate) frame: Frame,
    /// What the open notch was opened for; decides which events fold it early.
    pub(crate) open_cause: OpenCause,
    pub(crate) held: HeldDrag,
    /// Bumped on every state change that schedules a collapse, so stale timers do nothing.
    pub(crate) collapse_generation: u64,
    /// The chip the left button went down on, and where: it becomes a drag out once moved.
    pub(crate) press: Option<(usize, Point<Pixels>)>,
    /// A chip is being dragged out; the system's drag loop is running.
    pub(crate) drag_out: bool,
    /// A chip's right-click menu is up.
    pub(crate) chip_menu: bool,
    /// Writes the ledge to its state file on a thread of its own; `None` when saving is off.
    pub(crate) writer: Option<state::Writer>,
    /// Each chip's thumbnail or icon, by its path; a chip without one shows a type badge.
    pub(crate) icons: HashMap<PathBuf, Arc<RenderImage>>,
    pub(crate) media: now_playing::Media,
    pub(crate) hud: hud::State,
    pub(crate) glance: glance::State,
    pub(crate) kits: kits::State,
    pub(crate) pager: pager::State,
    pub(crate) settings: settings::State,
    pub(crate) stash: Option<Entity<stash::Stash>>,
}

impl Island {
    pub(crate) fn new(
        hwnd: Option<HWND>,
        scale: f32,
        frame: Frame,
        persistence: state::Persistence,
    ) -> Self {
        let rest = config::get().rest;
        Self {
            mode: rest,
            rest,
            at_edge: false,
            width: Spring::new(rest.size().0, SpringConfig::ISLAND),
            height: Spring::new(rest.size().1, SpringConfig::ISLAND),
            last_frame: None,
            ledge: persistence.ledge,
            hwnd,
            scale,
            frame,
            open_cause: OpenCause::Opened,
            held: HeldDrag::default(),
            collapse_generation: 0,
            press: None,
            drag_out: false,
            chip_menu: false,
            writer: persistence.writer,
            icons: HashMap::new(),
            media: Default::default(),
            hud: Default::default(),
            glance: Default::default(),
            kits: Default::default(),
            pager: Default::default(),
            settings: Default::default(),
            stash: None,
        }
    }

    pub(crate) fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if mode == Mode::Open && self.mode != Mode::Open {
            self.opened(cx);
        }
        self.mode = mode;
        os::escape::take(mode == Mode::Open && self.open_cause.escape_folds());
        self.retarget();
        if mode == Mode::Open {
            self.prune_missing(cx);
        }
        cx.notify();
    }

    /// Open the notch. `cause` is what it is waiting for: a `Timed` one folds on its
    /// own timer; a `Drag` one waits for a drag in progress to end, land, or be refused.
    pub(crate) fn open_tray(&mut self, cause: OpenCause, cx: &mut Context<Self>) {
        self.collapse_generation += 1;
        self.show_open_for(cause, cx);
        if let Some(after) = cause.folds_after() {
            self.schedule_collapse(after, cx);
        }
    }

    pub(crate) fn schedule_collapse(&mut self, after: Duration, cx: &mut Context<Self>) {
        self.collapse_generation += 1;
        let generation = self.collapse_generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(after).await;
            this.update(cx, |this, cx| {
                if this.collapse_generation != generation || this.drag_out || this.chip_menu {
                    return;
                }
                // The cursor is asked directly rather than remembered: a hover state that
                // missed its "leave" (a drag took over the mouse) must not pin the notch open.
                if this.hwnd.is_some_and(os::cursor_over) {
                    // Still being used; look again later, in case no "leave" ever arrives.
                    this.schedule_collapse(after, cx);
                } else {
                    this.set_mode(this.resting(), cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn on_hook(&mut self, event: HookEvent, cx: &mut Context<Self>) {
        log(&format!("hook {event:?} (mode {:?})", self.mode));
        match event {
            // The stash's.
            HookEvent::Jiggle => {}
            HookEvent::Edge { at_edge, pressed } => {
                self.at_edge = at_edge;
                if at_edge && self.at_rest() && !frame::fullscreen(self.hwnd) {
                    if pressed {
                        // Something is being dragged up here: give it somewhere to land.
                        if self.held.may_open_tray() {
                            self.open_tray(OpenCause::Drag, cx);
                        }
                    } else if self.mode == Mode::Hidden {
                        self.schedule_reveal(cx);
                    }
                }
            }
            HookEvent::ButtonUp => {
                self.held.release();
                if self.mode == Mode::Open && !self.drag_out {
                    self.schedule_collapse(COLLAPSE_AFTER_RELEASE, cx);
                }
            }
        }
    }

    /// Bring the notch down if the cursor is still resting on the edge after a moment, so
    /// sweeping across the top of the screen doesn't flash it.
    pub(crate) fn schedule_reveal(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REVEAL_AFTER).await;
            this.update(cx, |this, cx| {
                if this.at_edge && this.mode == Mode::Hidden && !frame::fullscreen(this.hwnd) {
                    this.set_mode(Mode::Peek, cx);
                    this.schedule_collapse(PEEK_LINGER, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// The drop target refused a drag crossing the island. If the open notch only opened
    /// for that drag (one brought to the edge), its payload can never land: fold it away.
    pub(crate) fn on_drop_event(&mut self, event: DropEvent, cx: &mut Context<Self>) {
        log(&format!("drop-target {event:?} (mode {:?})", self.mode));
        if event != DropEvent::Refused {
            return;
        }
        self.held.refuse();
        if self.mode == Mode::Open && self.open_cause.closed_by_refusal() {
            self.fold(cx);
        }
    }

    pub(crate) fn on_hover(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if self.drag_out || self.chip_menu || self.mode == self.resting() {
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
}

impl Render for Island {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        log("render");
        let now = Instant::now();
        let dt = self
            .last_frame
            .map(|t| now.duration_since(t).as_secs_f32())
            .unwrap_or(1.0 / 120.0);
        let moving = self.step_springs(dt);
        self.last_frame = moving.then_some(now);
        if moving {
            window.request_animation_frame();
        }
        let ((width, height), strip) = (stretched(&self.width, &self.height), self.pager.strip());
        let (scale, open) = (window.scale_factor(), self.mode == Mode::Open);
        self.frame.sync(width, height, strip, scale, open, cx);
        // The window resizes asynchronously, a moment after this frame. Draw to the size it
        // really has, so the notch's edge always lines up with the window's (and the blur's).
        let (viewport, target) = (window.viewport_size(), self.height.target);
        let (notch, _) = self.frame.outline(viewport);
        let show_tray = self.shows_tray(notch.body_width, notch.height);

        let content = if show_tray {
            self.open_content(cx).into_any_element()
        } else if notch.height >= 20.0 {
            self.peek_content(window, cx).into_any_element()
        } else {
            div().into_any_element()
        };

        div()
            .id("island")
            .relative()
            .w(viewport.width)
            .h(viewport.height)
            .text_color(rgb(0xffffff))
            .children(self.frame.draw(viewport, target, content, self.capsule(cx)))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _window, cx| {
                let names: Vec<String> = paths
                    .paths()
                    .iter()
                    .filter_map(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .collect();
                log(&format!("drop {names:?}"));
                let added = this.add_paths(paths.paths().to_vec(), cx);
                log(&format!("ledge {} (+{added})", this.ledge.len()));
                // Open so the file is seen to land, then fold away unless the cursor is on it.
                this.open_tray(OpenCause::Dropped, cx);
            }))
            .on_hover(cx.listener(|this, hovered: &bool, _window, cx| this.on_hover(*hovered, cx)))
            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| this.clicked(cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|_, _: &MouseDownEvent, _window, cx| {
                    // Without a tray icon (BREVE_NO_TRAY, or it could not start) there is no menu,
                    // and this would otherwise leave no way to quit.
                    if !tray::show_menu() {
                        cx.quit();
                    }
                }),
            )
    }
}
