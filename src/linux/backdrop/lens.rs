//! The open notch's lens on Linux: the screen behind it read once as it opens
//! (`glass::capture`), then bent and blurred by `glass`'s shader onto a subsurface under the
//! island on each frame of its spring that moves it. It doesn't follow the screen after that.

use std::cell::{OnceCell, RefCell};
use std::io;
use std::rc::Rc;

use glass::capture::{self, Backend};
use glass::{Gpu, Painter, Placed, Source};
use model::float::Rect;
use model::lens::source;

use super::Outline;
use super::subsurface::Subsurface;
use crate::log::log;
use crate::look;
use crate::os::{self, HWND};

thread_local! {
    /// The device and shaders, made once: compiling them is most of a lens's cost.
    static GPU: OnceCell<Option<Gpu>> = const { OnceCell::new() };
}

#[derive(Clone)]
pub(super) struct Lens(Rc<RefCell<State>>);

struct State {
    gpu: Gpu,
    /// Before the subsurface, which it draws on: dropped first.
    painter: Painter,
    subsurface: Subsurface,
    backend: Backend,
    /// The screen as it was when the notch last opened, while it is open, and where that is on
    /// the screen in physical pixels.
    source: Option<(Source, Rect)>,
    /// What was last drawn from that reading: a frame that changes nothing draws nothing.
    drawn: Option<Placed>,
    /// The page capsule, drawn as the lens's second shape.
    capsule: Option<Outline>,
}

impl Lens {
    pub(super) fn new(island: HWND) -> io::Result<Self> {
        let unsupported = |why: String| io::Error::new(io::ErrorKind::Unsupported, why);
        let backend = capture::detect().map_err(|why| unsupported(why.to_string()))?;
        let gpu = GPU.with(|gpu| {
            gpu.get_or_init(|| Gpu::new().inspect_err(|why| log(&format!("{why}"))).ok())
                .clone()
        });
        let gpu = gpu.ok_or_else(|| unsupported("no Vulkan".into()))?;
        let (display, parent) = (os::wayland_display(), std::ptr::NonNull::new(island.0));
        let subsurface = display
            .zip(parent)
            .and_then(|(display, parent)| Subsurface::new(display, parent))
            .ok_or_else(|| unsupported("no subsurface under the island".into()))?;
        let target = subsurface
            .target()
            .ok_or_else(|| unsupported("no subsurface handle".into()))?;
        let painter = Painter::new(&gpu, target).map_err(|why| unsupported(why.to_string()))?;
        Ok(Self(Rc::new(RefCell::new(State {
            gpu,
            painter,
            subsurface,
            backend,
            source: None,
            drawn: None,
            capsule: None,
        }))))
    }

    /// Draw for a window of `size` on a monitor of `scale`, shaped to `outline`. False where it
    /// can't, where the notch keeps its tint.
    pub(super) fn show(&self, size: (i32, i32), scale: f32, outline: Outline) -> bool {
        let Ok(mut state) = self.0.try_borrow_mut() else {
            return false;
        };
        match state.show(size, scale, outline) {
            Ok(()) => true,
            Err(why) => {
                log(&format!("lens glass failed ({why}); tint"));
                state.hide();
                false
            }
        }
    }

    pub(super) fn hide(&self) {
        if let Ok(mut state) = self.0.try_borrow_mut() {
            state.hide();
        }
    }

    /// Bend behind the page capsule too, or no longer, from the next drawing on. Drawing now as
    /// well would present twice before the island commits, which waits on a frame that never comes.
    pub(super) fn set_capsule(&self, capsule: Option<Outline>) {
        if let Ok(mut state) = self.0.try_borrow_mut() {
            state.capsule = capsule;
        }
    }
}

impl State {
    fn show(&mut self, size: (i32, i32), scale: f32, outline: Outline) -> Result<(), String> {
        // A buffer scale is whole; a fractional one would need a viewport sized to the painter's
        // buffer, which grows on its own.
        if scale.fract() != 0.0 {
            return Err(format!("fractional scale {scale}"));
        }
        // The island is centred on the first output's top edge (see `os::window_kind`).
        let (monitor, _) = os::monitor_at((0, 0)).ok_or("no output")?;
        let left = (monitor.left + monitor.right) / 2 - size.0 / 2;
        if self.source.is_none() {
            // Before the notch grows over it: what is behind, with only the peek's black over it.
            let rect = source(left + size.0 / 2, monitor.top, scale, monitor);
            let image = capture::read(self.backend, rect).map_err(|why| why.to_string())?;
            let read = self.gpu.source(&image).map_err(|why| why.to_string())?;
            self.source = Some((read, rect));
        }
        let (read, reading) = self.source.as_ref().ok_or("no reading")?;
        self.subsurface.set_scale(scale as i32);
        let placed = Placed {
            origin: (left - reading.left, monitor.top - reading.top),
            size: (size.0.max(1) as u32, size.1.max(1) as u32),
            scale,
            outline: glass_outline(outline),
            blur: look::material().blur(),
            optics: look::recipe().optics,
            capsule: self.capsule.map(glass_outline),
        };
        if self.drawn == Some(placed) {
            return Ok(());
        }
        self.painter
            .draw(read, placed)
            .map_err(|why| why.to_string())?;
        self.drawn = Some(placed);
        Ok(())
    }

    /// Clear the subsurface and forget the reading, so the next opening reads the screen again.
    fn hide(&mut self) {
        self.drawn = None;
        let Some((read, _)) = self.source.take() else {
            return;
        };
        let clear = Placed {
            origin: (0, 0),
            size: (1, 1),
            scale: 1.0,
            outline: glass::Outline::default(),
            blur: 0.0,
            optics: look::recipe().optics,
            capsule: None,
        };
        if let Err(why) = self.painter.draw(&read, clear) {
            log(&format!("lens glass not cleared ({why})"));
        }
    }
}

fn glass_outline(outline: Outline) -> glass::Outline {
    glass::Outline {
        x: outline.x,
        y: outline.y,
        width: outline.width,
        height: outline.height,
        radius: outline.radius,
    }
}
