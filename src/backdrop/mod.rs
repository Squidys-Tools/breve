//! The glass behind the notch, drawn under GPUI's content in any shape we ask for
//! (docs/internals/glass.md).
//!
//! [`Live`] is DWM's live copy of what is behind the window, blurred and saturated by amounts we
//! choose. Where that is refused, [`Host`] is the system's host backdrop, whose blur is fixed.
//! The open notch and the floating player can also have a [`Lens`]: our own shader, which bends
//! what is behind it.

mod host;
mod lens;
pub(crate) use lens::{ready_petals, snapshot};
mod live;

use model::float::Rect;
use model::petal::Floating;
use windows::Win32::Foundation::HWND;

use self::host::{Host, HostShape};
use self::lens::{Holder, Lens};
use self::live::{Live, LiveShape};
use crate::log;

/// How much more saturated the glass is than the desktop behind it, as Droppy's glass borrows the
/// colour behind it rather than greying it.
const SATURATION: f32 = 1.45;

/// Whether the glass takes a new shape a frame after the window's content that asked for it.
pub const A_FRAME_BEHIND: bool = false;

/// Which compositor glass to try.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// The live copy, falling back to the host backdrop.
    Live,
    /// Only the host backdrop.
    Host,
}

enum Compositor {
    Live(Live),
    Host(Host),
}

pub struct Backdrop {
    compositor: Compositor,
    lens: Option<Lens>,
}

impl Backdrop {
    /// Put the glass behind `hwnd`'s content. Fails where neither kind can start (before
    /// Windows 11), where the caller falls back to window-wide acrylic. The compositor needn't be
    /// told where a window stays put (`_still`).
    pub fn new(
        hwnd: HWND,
        kind: Kind,
        _still: Option<(Rect, f32)>,
        cx: &mut gpui::App,
    ) -> windows::core::Result<Self> {
        let compositor = match kind {
            Kind::Live => match Live::new(hwnd, cx) {
                Ok(live) => Compositor::Live(live),
                Err(e) => {
                    log(&format!("live glass unavailable ({e}); host backdrop"));
                    Compositor::Host(Host::new(hwnd, cx)?)
                }
            },
            Kind::Host => Compositor::Host(Host::new(hwnd, cx)?),
        };
        Ok(Self {
            compositor,
            lens: None,
        })
    }

    /// Give the open notch the lens glass, following the screen if `live`. Without it, the
    /// compositor glass shows there too.
    pub fn with_lens(mut self, hwnd: HWND, live: bool, cx: &mut gpui::App) -> Self {
        let shared = match &self.compositor {
            Compositor::Live(_) => live::made(cx),
            Compositor::Host(_) => None,
        };
        match Lens::new(hwnd, Holder::Notch, live, shared, cx) {
            Ok(lens) => self.lens = Some(lens),
            Err(e) => log(&format!("lens glass unavailable ({e})")),
        }
        self
    }

    /// Give a floating window of at most `reach` (logical pixels) the lens glass, only over the
    /// live glass. It follows the screen if `live`; a still reading suits only a window that
    /// never moves (the window switcher).
    pub fn with_floating_lens(
        mut self,
        hwnd: HWND,
        reach: (f32, f32),
        live: bool,
        cx: &mut gpui::App,
    ) -> Self {
        let Compositor::Live(_) = &self.compositor else {
            return self;
        };
        let shared = live::made(cx);
        match Lens::new(hwnd, Holder::Floating { reach }, live, shared, cx) {
            Ok(lens) => self.lens = Some(lens),
            Err(e) => log(&format!("floating lens glass unavailable ({e})")),
        }
        self
    }

    /// The same, of clear glass: the window switcher's panel.
    pub fn with_panel_lens(
        self,
        hwnd: HWND,
        reach: (f32, f32),
        live: bool,
        cx: &mut gpui::App,
    ) -> Self {
        let made = self.with_floating_lens(hwnd, reach, live, cx);
        if let Some(lens) = &made.lens {
            lens.be_panel();
        }
        made
    }

    pub fn has_lens(&self) -> bool {
        self.lens.is_some()
    }

    /// Whether the panel's glass can be separate petals ([`Shape::set_petals`]).
    pub fn has_petals(&self) -> bool {
        self.lens.as_ref().is_some_and(Lens::has_petals)
    }

    /// The compositor glass is behind every window that has a [`Backdrop`].
    pub fn is_bare(&self, _open: bool) -> bool {
        false
    }

    /// The *Live glass* setting.
    pub fn set_live_lens(&self, live: bool) {
        if let Some(lens) = &self.lens {
            lens.set_live(live);
        }
    }

    /// The handle to reshape the glass from a task; cheap to clone.
    pub fn shape(&self) -> Shape {
        Shape {
            compositor: match &self.compositor {
                Compositor::Live(live) => CompositorShape::Live(live.shape()),
                Compositor::Host(host) => CompositorShape::Host(host.shape()),
            },
            lens: self.lens.clone(),
        }
    }

    /// The page capsule's pane: its glass where the window's lens doesn't draw it.
    pub fn capsule(&self) -> CapsuleShape {
        CapsuleShape {
            compositor: match &self.compositor {
                Compositor::Live(live) => CompositorShape::Live(live.capsule()),
                Compositor::Host(host) => CompositorShape::Host(host.capsule()),
            },
            lens: self.lens.clone(),
        }
    }
}

/// A rounded rectangle in physical pixels of the window's client area. Parts outside the window
/// are cut off with it, which is how the notch gets a square top: its rounded top corners sit
/// above the window.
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

#[derive(Clone)]
enum CompositorShape {
    Live(LiveShape),
    Host(HostShape),
}

impl CompositorShape {
    fn set(&self, origin: (i32, i32), scale: f32, outline: Outline) {
        match self {
            CompositorShape::Live(live) => live.set(origin, scale, outline),
            CompositorShape::Host(host) => host.set(outline),
        }
    }
}

#[derive(Clone)]
pub struct Shape {
    compositor: CompositorShape,
    lens: Option<Lens>,
}

impl Shape {
    /// Draw `petals` in the panel's place, if any, from a task: drawing may move the lens's window.
    pub fn set_petals(&self, petals: Option<Floating>, cx: &mut gpui::App) {
        if let Some(lens) = self.lens.clone() {
            lens.set_petals(petals);
            cx.spawn(async move |_| lens.draw_petals()).detach();
        }
    }

    /// Shape the glass of a window whose top-left corner is at `origin` and whose size is `size`
    /// (physical screen pixels), on a monitor of `scale`. The lens takes the glass while `open`, and
    /// draws the page capsule's with it.
    pub fn set(
        &self,
        origin: (i32, i32),
        size: (i32, i32),
        scale: f32,
        outline: Outline,
        capsule: Bar,
        open: bool,
    ) {
        let lensed = open
            && outline.height > 0.0
            && self
                .lens
                .as_ref()
                .is_some_and(|lens| lens.show(origin, size, scale, outline, capsule));
        if !lensed && let Some(lens) = &self.lens {
            lens.hide();
        }
        // The lens is under the island; the compositor glass would hide it.
        let outline = if lensed && let Some(lens) = &self.lens {
            let compositor = self.compositor.clone();
            lens.stand_in(move || compositor.set(origin, scale, outline));
            Outline {
                height: 0.0,
                ..outline
            }
        } else {
            outline
        };
        self.compositor.set(origin, scale, outline);
    }

    /// The window has been raised: put the notch's lens back under it.
    pub fn restack(&self) {
        if let Some(lens) = &self.lens {
            lens.restack();
        }
    }
}

/// The handle to reshape the page capsule's glass, after the window's.
#[derive(Clone)]
pub struct CapsuleShape {
    compositor: CompositorShape,
    lens: Option<Lens>,
}

impl CapsuleShape {
    pub fn set_capsule(&self, origin: (i32, i32), scale: f32, outline: Outline) {
        let lensed = self.lens.as_ref().is_some_and(Lens::is_up);
        let height = if lensed { 0.0 } else { outline.height };
        self.compositor
            .set(origin, scale, Outline { height, ..outline });
    }
}
