//! The lens on Linux: the screen behind a window read once (`glass::capture`), then bent and
//! blurred by `glass`'s shader onto a subsurface under the window, on each frame of its spring
//! that moves it. It doesn't follow the screen after that.

use std::cell::OnceCell;
use std::rc::Rc;

use glass::capture::{self, Backend};
use glass::{Gpu, Painter, Placed, Source};
use model::float::Rect;
use model::lens::{behind, source};
use model::petal::Floating;

use super::link::Link;
use super::subsurface::Subsurface;
use super::{Bar, Outline};
use crate::log::log;
use crate::look;
use crate::os::{self, HWND};

thread_local! {
    /// The device and shaders, made once: compiling them is most of a lens's cost.
    static GPU: OnceCell<Option<Gpu>> = const { OnceCell::new() };
}

pub(super) struct Lens {
    gpu: Gpu,
    /// Before the subsurface, which it draws on: dropped first.
    painter: Painter,
    subsurface: Subsurface,
    backend: Backend,
    /// The screen as last read, while the lens is up, and where that is on the screen in physical
    /// pixels.
    source: Option<(Source, Rect)>,
    /// What was last drawn from that reading: a frame that changes nothing draws nothing.
    drawn: Option<Placed>,
}

impl Lens {
    pub fn new(link: Rc<Link>, hwnd: HWND) -> Result<Self, String> {
        let backend = capture::detect().map_err(|why| why.to_string())?;
        let gpu = GPU.with(|gpu| {
            gpu.get_or_init(|| Gpu::new().inspect_err(|why| log(&format!("{why}"))).ok())
                .clone()
        });
        let gpu = gpu.ok_or("no Vulkan")?;
        let subsurface = Subsurface::new(link, hwnd).ok_or("no subsurface under the window")?;
        let target = subsurface.target().ok_or("no subsurface handle")?;
        let painter = Painter::new(&gpu, target).map_err(|why| why.to_string())?;
        Ok(Self {
            gpu,
            painter,
            subsurface,
            backend,
            source: None,
            drawn: None,
        })
    }

    /// Read the screen where a window is about to open at `place`, before it covers it.
    pub fn read_ahead(&mut self, place: Rect, scale: f32) -> Result<(), String> {
        let middle = ((place.left + place.right) / 2, place.top);
        let (monitor, _) = os::monitor_at(middle).ok_or("no output")?;
        self.read(behind(place, scale, monitor))
    }

    /// Read the screen where a window hanging from the top edge is about to open, unless it has
    /// been: before it grows over it, with only the peek's black there.
    pub fn read_behind(&mut self, scale: f32, outline: Outline) {
        if self.source.is_some() || !hangs(outline) {
            return;
        }
        let read =
            (os::monitor_at((0, 0)).ok_or_else(|| "no output".into())).and_then(|(monitor, _)| {
                let center = (monitor.left + monitor.right) / 2;
                self.read(source(center, monitor.top, scale, monitor))
            });
        if let Err(why) = read {
            log(&format!("no lens glass ({why})"));
        }
    }

    fn read(&mut self, rect: Rect) -> Result<(), String> {
        let image = capture::read(self.backend, rect).map_err(|why| why.to_string())?;
        let read = self.gpu.source(&image).map_err(|why| why.to_string())?;
        self.source = Some((read, rect));
        Ok(())
    }

    /// Draw for a window of `size` at `origin` on a monitor of `scale`, shaped to `outline`. False
    /// where it can't.
    #[expect(clippy::too_many_arguments, reason = "one frame's shape")]
    pub fn show(
        &mut self,
        origin: (i32, i32),
        size: (i32, i32),
        scale: f32,
        outline: Outline,
        capsule: Bar,
        panel: bool,
        petals: Option<&Floating>,
    ) -> bool {
        let drawn = self.draw(origin, size, scale, outline, capsule, panel, petals);
        if let Err(why) = &drawn {
            log(&format!("lens glass failed ({why})"));
            self.hide();
            self.source = None;
        }
        drawn.is_ok()
    }

    #[expect(clippy::too_many_arguments, reason = "one frame's shape")]
    fn draw(
        &mut self,
        origin: (i32, i32),
        size: (i32, i32),
        scale: f32,
        outline: Outline,
        capsule: Bar,
        panel: bool,
        petals: Option<&Floating>,
    ) -> Result<(), String> {
        let origin = if hangs(outline) {
            // Hanging from the top edge, where the compositor centres it itself.
            let (monitor, _) = os::monitor_at((0, 0)).ok_or("no output")?;
            ((monitor.left + monitor.right) / 2 - size.0 / 2, monitor.top)
        } else {
            origin
        };
        let (read, reading) = self.source.as_ref().ok_or("no reading")?;
        let placed = Placed {
            origin: (origin.0 - reading.left, origin.1 - reading.top),
            size: (size.0.max(1) as u32, size.1.max(1) as u32),
            scale,
            outline: drawn_as(outline),
            blur: look::material().lens_blur(panel),
            panel,
            capsule: drawn_as(capsule.outline),
            capsule_blur: look::material().capsule_blur(),
            drop: drawn_as(capsule.drop),
            melted: capsule.melted,
            petals: petals.map(|petals| floating(petals, scale)),
        };
        if self.drawn == Some(placed) {
            return Ok(());
        }
        self.subsurface.show(placed.size, scale);
        let drawn = (self.painter.draw(read, placed)).map_err(|why| why.to_string())?;
        self.drawn = drawn.then_some(placed);
        Ok(())
    }

    /// Clear the subsurface and forget the reading, so the next opening reads the screen again.
    pub fn hide(&mut self) {
        // Not drawn yet, a reading is for the opening to come.
        if self.drawn.take().is_none() {
            return;
        }
        let Some((read, _)) = self.source.take() else {
            return;
        };
        let clear = Placed {
            origin: (0, 0),
            size: (1, 1),
            scale: 1.0,
            outline: glass::Outline::default(),
            blur: 0.0,
            panel: false,
            capsule: glass::Outline::default(),
            capsule_blur: 0.0,
            drop: glass::Outline::default(),
            melted: 0.0,
            petals: None,
        };
        self.subsurface.show(clear.size, clear.scale);
        if let Err(why) = self.painter.draw(&read, clear) {
            log(&format!("lens glass not cleared ({why})"));
        }
    }
}

fn floating(petals: &Floating, scale: f32) -> glass::Petals {
    let mut outline_held = [[0.0; 4]; 32];
    let corners = petals.held.iter().take(64);
    let count = corners.len();
    for (at, (x, y)) in corners.enumerate() {
        outline_held[at / 2][at % 2 * 2] = x * scale;
        outline_held[at / 2][at % 2 * 2 + 1] = y * scale;
    }
    let least =
        |axis: fn(&(f32, f32)) -> f32| petals.held.iter().map(axis).fold(f32::MAX, f32::min);
    let most = |axis: fn(&(f32, f32)) -> f32| petals.held.iter().map(axis).fold(f32::MIN, f32::max);
    let (left, right) = (least(|at| at.0), most(|at| at.0));
    let (top, bottom) = (least(|at| at.1), most(|at| at.1));
    let held_round = [
        (left + right) / 2.0,
        (top + bottom) / 2.0,
        (right - left).hypot(bottom - top) / 2.0,
        0.0,
    ];
    glass::Petals {
        petals: [
            petals.count as f32,
            petals.turn,
            petals.band.0 * scale,
            petals.band.1 * scale,
        ],
        petal: [petals.half_gap, petals.corner, petals.middle, petals.joins].map(|v| v * scale),
        held: [count as f32, petals.runs * scale, 0.0, 0.0],
        held_round: held_round.map(|v| v * scale),
        outline_held,
    }
}

fn drawn_as(outline: Outline) -> glass::Outline {
    glass::Outline {
        x: outline.x,
        y: outline.y,
        width: outline.width,
        height: outline.height,
        radius: outline.radius,
    }
}

/// Whether `outline` is a notch's, whose top corners are above its window.
fn hangs(outline: Outline) -> bool {
    outline.y < 0.0
}
