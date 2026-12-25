//! The glass behind breve's windows on Linux (docs/internals/glass.md): the compositor's blur
//! where it has one ([`Blur`]), and the [`Lens`], which reads the screen once as a window opens,
//! where it can be read. A window that gets neither is drawn denser instead.

mod blur;
mod lens;
mod link;
mod subsurface;

use std::cell::{Cell, RefCell};
use std::convert::Infallible;
use std::rc::{Rc, Weak};

use model::float::Rect;
use model::petal::Floating;

use self::blur::Blur;
use self::lens::Lens;
use self::link::Link;
use crate::log::log;
use crate::look;
use crate::os::{self, HWND};

/// Whether the glass takes a new shape a frame after the window's content that asked for it, as
/// [`Shape::set`] has it wait to.
pub const A_FRAME_BEHIND: bool = true;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Live,
    Host,
}

thread_local! {
    /// Every window's glass, to let go of as the app quits.
    static OPEN: RefCell<Vec<Weak<RefCell<Option<Panes>>>>> = const { RefCell::new(Vec::new()) };
    static CLOSES: Cell<bool> = const { Cell::new(false) };
}

/// One window's glass; empty once the app quits.
pub struct Backdrop {
    hwnd: HWND,
    panes: Rc<RefCell<Option<Panes>>>,
}

#[derive(Default)]
struct Panes {
    blur: Option<Blur>,
    lens: Option<Lens>,
    /// Where a window that stays put opens, and its scale.
    still: Option<(Rect, f32)>,
    /// The lens is the window's only glass, whether it asked for one or not.
    stands_in: bool,
    /// The lens is a clear panel's.
    panel: bool,
    /// Follow the screen, which only the compositor's blur can.
    live: bool,
    /// The lens was last wanted and couldn't draw.
    failed: bool,
    /// The lens is up, and draws the page capsule's glass too.
    lensed: bool,
    /// Separate petals in place of the panel, and what it was last shaped to.
    petals: Option<Floating>,
    body: Option<Body>,
}

type Body = ((i32, i32), (i32, i32), f32, Outline, Bar, bool);

impl Panes {
    fn blurs(&self) -> bool {
        self.blur.as_ref().is_some_and(Blur::works)
    }

    fn bends(&self) -> bool {
        self.lens.is_some() && !(self.live && self.blurs())
    }

    fn lensed(&self, outline: Outline, open: bool) -> bool {
        outline.height > 0.0 && (open || self.stands_in) && self.bends()
    }

    fn set_body(
        &mut self,
        origin: (i32, i32),
        size: (i32, i32),
        scale: f32,
        outline: Outline,
        capsule: Bar,
        open: bool,
    ) {
        self.body = Some((origin, size, scale, outline, capsule, open));
        let wanted = self.lensed(outline, open);
        let (panel, petals) = (self.panel, self.petals.as_ref());
        let lensed = self.lens.as_mut().is_some_and(|lens| {
            let shown = wanted && lens.show(origin, size, scale, outline, capsule, panel, petals);
            if !shown {
                lens.hide();
            }
            shown
        });
        self.lensed = lensed;
        self.failed = wanted && !lensed;
        if let Some(blur) = &mut self.blur {
            blur.set_body(if lensed { Outline::default() } else { outline }, scale);
        }
    }

    fn set_capsule(&mut self, scale: f32, outline: Outline) {
        let lensed = self.lensed;
        if let Some(blur) = &mut self.blur {
            blur.set_capsule(if lensed { Outline::default() } else { outline }, scale);
        }
    }
}

impl Backdrop {
    /// `still` is where the window opens, in physical pixels, if it stays there until it closes:
    /// with no blur to be had, it gets a lens over what is there now.
    pub fn new(
        hwnd: HWND,
        _kind: Kind,
        still: Option<(Rect, f32)>,
        cx: &mut gpui::App,
    ) -> Result<Self, Infallible> {
        let blur = Link::shared().and_then(|link| Blur::new(link, hwnd));
        let made = Self {
            hwnd,
            panes: Rc::new(RefCell::new(Some(Panes {
                blur,
                still,
                ..Default::default()
            }))),
        };
        OPEN.with_borrow_mut(|open| {
            open.retain(|panes| panes.strong_count() > 0);
            open.push(Rc::downgrade(&made.panes));
        });
        // The glass is on GPUI's Wayland connection, which closes as the app quits, before the
        // windows are dropped.
        if !CLOSES.replace(true) {
            cx.on_app_quit(|_| {
                let open = OPEN.take();
                for panes in open.iter().filter_map(Weak::upgrade) {
                    panes.borrow_mut().take();
                }
                async {}
            })
            .detach();
        }
        if still.is_some() && look::lens().is_some() && !made.blurs() {
            made.add_lens();
            made.with(|panes| panes.stands_in = true);
        }
        Ok(made)
    }

    fn with<R>(&self, act: impl FnOnce(&mut Panes) -> R) -> Option<R> {
        self.panes.borrow_mut().as_mut().map(act)
    }

    fn blurs(&self) -> bool {
        self.with(|panes| panes.blurs()).unwrap_or(false)
    }

    fn add_lens(&self) {
        self.with(|panes| {
            if panes.lens.is_some() {
                return;
            }
            let lens = Link::shared()
                .ok_or_else(|| "not on Wayland".into())
                .and_then(|link| Lens::new(link, self.hwnd))
                .and_then(|mut lens| {
                    // Before the window is first drawn, over what it is to show.
                    if let Some((place, scale)) = panes.still {
                        lens.read_ahead(place, scale)?;
                    }
                    Ok(lens)
                });
            panes.lens = (lens.inspect_err(|why| log(&format!("no lens glass ({why})")))).ok();
        });
    }

    pub fn with_lens(self, _hwnd: HWND, live: bool, _cx: &mut gpui::App) -> Self {
        self.add_lens();
        self.set_live_lens(live);
        self
    }

    /// The same, of clear glass, for a panel that stays put.
    pub fn with_panel_lens(
        self,
        hwnd: HWND,
        reach: (f32, f32),
        live: bool,
        cx: &mut gpui::App,
    ) -> Self {
        self.with(|panes| panes.panel = true);
        self.with_floating_lens(hwnd, reach, live, cx)
    }

    /// A lens for a window that floats, if it stays put. Over one that moves a reading goes stale at
    /// once, so its only glass is the compositor's blur.
    pub fn with_floating_lens(
        self,
        _hwnd: HWND,
        _reach: (f32, f32),
        live: bool,
        _cx: &mut gpui::App,
    ) -> Self {
        self.set_live_lens(live);
        if !live {
            self.add_lens();
        }
        self
    }

    pub fn has_lens(&self) -> bool {
        self.with(|panes| panes.bends()).unwrap_or(false)
    }

    /// Whether the panel's glass can be separate petals ([`Shape::set_petals`]).
    pub fn has_petals(&self) -> bool {
        (self.with(|panes| panes.panel && panes.bends() && !panes.failed)).unwrap_or(false)
    }

    /// Whether nothing softens what is behind the window, which is drawn denser then.
    pub fn is_bare(&self, open: bool) -> bool {
        (self.with(|panes| !panes.blurs() && !(panes.bends() && (open || panes.stands_in))))
            .unwrap_or(true)
    }

    pub fn set_live_lens(&self, live: bool) {
        self.with(|panes| panes.live = live);
    }

    pub fn shape(&self) -> Shape {
        Shape {
            hwnd: self.hwnd,
            panes: self.panes.clone(),
        }
    }

    /// The page capsule's: the same handle, reshaped with [`Shape::set_capsule`].
    pub fn capsule(&self) -> Shape {
        Shape {
            hwnd: self.hwnd,
            panes: self.panes.clone(),
        }
    }
}

/// A rounded rectangle in physical pixels of the window. Parts outside the window are cut off.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Outline {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
}

/// The page capsule under the notch, and the drop of glass its highlight is while held; what
/// isn't there has no height.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Bar {
    pub outline: Outline,
    pub drop: Outline,
    /// How far the drop has melted from solid (0) to glass (1).
    pub melted: f32,
}

/// The handle to reshape a window's glass from a task.
#[derive(Clone)]
pub struct Shape {
    hwnd: HWND,
    panes: Rc<RefCell<Option<Panes>>>,
}

impl Shape {
    /// Shape the glass of a window of `size` at `origin` (physical pixels) on a monitor of
    /// `scale`. The lens takes the glass from the blur while `open`, and the page capsule's with it.
    ///
    /// What is behind is read now, but the glass changes in the window's next frame, just before
    /// it is drawn: both then reach the screen in one commit, at one size.
    pub fn set(
        &self,
        origin: (i32, i32),
        size: (i32, i32),
        scale: f32,
        outline: Outline,
        capsule: Bar,
        open: bool,
    ) {
        if let Some(panes) = self.panes.borrow_mut().as_mut()
            && panes.lensed(outline, open)
            && let Some(lens) = &mut panes.lens
        {
            lens.read_behind(scale, outline);
        }
        self.next_frame(move |panes| {
            panes.set_body(origin, size, scale, outline, capsule, open);
        });
    }

    /// Draw `petals` in the panel's place, if any.
    pub fn set_petals(&self, petals: Option<Floating>, _cx: &mut gpui::App) {
        self.next_frame(move |panes| {
            panes.petals = petals;
            if let Some((origin, size, scale, outline, capsule, open)) = panes.body {
                panes.set_body(origin, size, scale, outline, capsule, open);
            }
        });
    }

    /// Shape the page capsule's glass, after the window's.
    pub fn set_capsule(&self, _origin: (i32, i32), scale: f32, outline: Outline) {
        self.next_frame(move |panes| panes.set_capsule(scale, outline));
    }

    fn next_frame(&self, change: impl FnOnce(&mut Panes) + 'static) {
        let panes = self.panes.clone();
        os::later(self.hwnd, move |window, _| {
            window.on_next_frame(move |window, _| {
                if let Some(panes) = panes.borrow_mut().as_mut() {
                    change(panes);
                    window.refresh();
                }
            });
        });
    }

    /// The subsurface stays under its window by itself.
    pub fn restack(&self) {}
}
