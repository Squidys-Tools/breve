//! breve's windows. Each is a part of Coffee's one canvas, on a layer surface of its own against an edge of the screen.

use std::rc::Rc;

use breve_core::{floating, stash, transform};
use coffee::Rect;
use model::rise::SIDE;
use smithay_client_toolkit::compositor::{CompositorState, FrameCallbackData, Region};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerSurface,
};
use wayland_client::QueueHandle;
use wayland_client::globals::GlobalList;
use wayland_client::protocol::wl_surface::WlSurface;

use crate::desk;
use crate::egl::{Canvas, Graphics};
use crate::failure::Outcome;
use crate::hanging;
use crate::scaling::Scaling;
use crate::window::Window;

/// Where on the screen a window is, which is also which one it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Hanging from the middle of the top edge, over everything.
    Top,
    /// In the bottom right corner, clear of panels.
    Corner,
    /// Floating wherever it was put.
    Stash,
    Player,
}

/// What breve wants of a window.
#[derive(Clone, Debug, Default)]
pub struct Wish {
    /// Where presses are breve's, from the window's top left.
    pub held: Vec<Rect>,
    /// How far from its corner it is, or for one that floats, where its middle is from the middle of the screen's top edge.
    pub at: (f32, f32),
    /// There is something in it to type into, for a click to give it the keyboard.
    pub typed: bool,
}

/// The corner's window from the edges, as far as the panel in it is meant to be.
const MARGIN: i32 = 16;

impl Place {
    /// What of Coffee's canvas it shows: each is beside the one before.
    pub const fn part(self) -> Rect {
        let (before, (w, h)) = match self {
            Place::Top => (None, hanging::TOP),
            Place::Corner => (Some(Place::Top), transform::STAGE),
            Place::Stash => (Some(Place::Corner), stash::STAGE),
            Place::Player => (Some(Place::Stash), floating::STAGE),
        };
        let x = match before {
            Some(before) => before.part().x + before.part().w,
            None => 0.0,
        };
        Rect { x, y: 0.0, w, h }
    }
}

/// Where presses go to it, in whole points: left, top, width and height.
type Held = Vec<(i32, i32, i32, i32)>;

/// Its fields go in this order: the pixels before the surface they are of.
pub struct Pane {
    pub place: Place,
    canvas: Option<Canvas>,
    scaling: Option<Scaling>,
    layer: LayerSurface,
    /// The compositor has said where it is, so it may be drawn.
    pub placed: bool,
    /// It was shown a frame, and the next has to wait until the compositor asks.
    pub waiting: bool,
    held: Option<Held>,
    keys: KeyboardInteractivity,
    /// Whether it was to have the keyboard, and to take it from a click.
    wanted: (bool, bool),
    at: (i32, i32),
    screen: (i32, i32),
    /// What it shows.
    version: Option<u64>,
}

impl Pane {
    pub fn new(
        place: Place,
        at: (f32, f32),
        screen: (i32, i32),
        globals: &GlobalList,
        queue: &QueueHandle<Window>,
        compositor: &CompositorState,
        layers: &LayerShell,
    ) -> Self {
        let surface = compositor.create_surface(queue);
        let layer =
            layers.create_layer_surface(queue, surface, Layer::Overlay, Some("breve"), None);
        let part = place.part();
        layer.set_size(part.w as u32, part.h as u32);
        match place {
            Place::Top => {
                layer.set_anchor(Anchor::TOP);
                layer.set_exclusive_zone(-1);
            }
            Place::Corner => layer.set_anchor(Anchor::BOTTOM | Anchor::RIGHT),
            Place::Stash | Place::Player => {
                layer.set_anchor(Anchor::TOP | Anchor::LEFT);
                layer.set_exclusive_zone(-1);
            }
        }
        let keys = KeyboardInteractivity::None;
        layer.set_keyboard_interactivity(keys);
        let scaling = Scaling::new(globals, queue, layer.wl_surface());
        let mut pane = Self {
            place,
            canvas: None,
            scaling,
            layer,
            placed: false,
            waiting: false,
            held: None,
            keys,
            wanted: (false, false),
            at: whole(at),
            screen,
            version: None,
        };
        pane.stand();
        pane.layer.commit();
        pane
    }

    pub fn surface(&self) -> &WlSurface {
        self.layer.wl_surface()
    }

    pub fn has_own_scale(&self) -> bool {
        self.scaling.is_some()
    }

    fn pixels(&self, scale: f32) -> (u32, u32) {
        let part = self.place.part();
        let pixels = |length: f32| (length * scale).round().max(1.0) as u32;
        (pixels(part.w), pixels(part.h))
    }

    /// Give it pixels, once it is placed.
    pub fn fill(&mut self, graphics: &Rc<Graphics>, scale: f32) -> Outcome<()> {
        if self.canvas.is_none() {
            let canvas = Canvas::new(graphics, self.layer.wl_surface(), self.pixels(scale))?;
            self.canvas = Some(canvas);
            self.resize(scale);
        }
        Ok(())
    }

    pub fn resize(&mut self, scale: f32) {
        let Some(canvas) = &self.canvas else {
            return;
        };
        canvas.resize(self.pixels(scale));
        let part = self.place.part();
        match &self.scaling {
            Some(scaling) => scaling.show_at((part.w, part.h)),
            None => self.layer.wl_surface().set_buffer_scale(scale as i32),
        }
        self.version = None;
    }

    /// Show what Coffee last drew, if its part of it is not what it shows already.
    pub fn show(&mut self, queue: &QueueHandle<Window>, scale: f32) -> Outcome<()> {
        let Some(canvas) = self.canvas.as_ref().filter(|_| !self.waiting) else {
            return Ok(());
        };
        let pixels = self.pixels(scale);
        let drawn = desk::with(|desk| -> Outcome<bool> {
            let Some(painter) = &desk.painter else {
                return Ok(false);
            };
            let part = painter.part(self.place.part());
            if self.version == Some(part.version) {
                return Ok(false);
            }
            canvas.draw_here()?;
            painter.draw(&part, pixels);
            self.version = Some(part.version);
            Ok(true)
        })?;
        if !drawn {
            return Ok(());
        }
        ask_for_next(&self.layer, queue);
        self.waiting = true;
        canvas.show()
    }

    /// Have the compositor say when the next frame is due, though this one is the same.
    pub fn wait(&mut self, queue: &QueueHandle<Window>) {
        ask_for_next(&self.layer, queue);
        self.waiting = true;
        self.layer.commit();
    }

    /// Take presses only where breve is, which `held` says from the window's top left.
    pub fn hold(&mut self, held: &[Rect], compositor: &CompositorState) -> Outcome<()> {
        let held: Held = (held.iter())
            .map(|rect| {
                let (left, right) = (rect.x.floor(), (rect.x + rect.w).ceil());
                let (top, bottom) = (rect.y.floor(), (rect.y + rect.h).ceil());
                let size = ((right - left) as i32, (bottom - top) as i32);
                (left as i32, top as i32, size.0, size.1)
            })
            .collect();
        if self.held.as_ref() != Some(&held) {
            let region = Region::new(compositor)?;
            for &(x, y, width, height) in &held {
                region.add(x, y, width, height);
            }
            let surface = self.layer.wl_surface();
            surface.set_input_region(Some(region.wl_region()));
            surface.commit();
            self.held = Some(held);
        }
        Ok(())
    }

    /// Be typed into from now on, or only once it is clicked, or never.
    pub fn take_keys(&mut self, now: bool, clicked: bool) {
        if self.wanted != (now, clicked) {
            self.wanted = (now, clicked);
            self.set_keys(match (now, clicked) {
                (true, _) => KeyboardInteractivity::Exclusive,
                (false, true) => KeyboardInteractivity::OnDemand,
                (false, false) => KeyboardInteractivity::None,
            });
        }
    }

    fn set_keys(&mut self, keys: KeyboardInteractivity) {
        if self.keys != keys {
            self.keys = keys;
            self.layer.set_keyboard_interactivity(keys);
            self.layer.commit();
        }
    }

    /// The keyboard has come to it. A palette keeps every key, while the others only ask for them first.
    pub fn has_keys(&mut self) {
        if self.place != Place::Top {
            self.set_keys(KeyboardInteractivity::OnDemand);
        }
    }

    pub fn put(&mut self, at: (f32, f32)) {
        let at = whole(at);
        if self.at != at {
            self.at = at;
            self.stand();
            self.layer.commit();
        }
    }

    /// Where on Coffee's canvas the screen's own edges are, as far as they can be told: left, top, right and bottom.
    pub fn edges(&self) -> [f32; 4] {
        let part = self.place.part();
        let (wide, tall) = (self.screen.0 as f32, self.screen.1 as f32);
        let (x, y) = self.margins();
        let (left, top) = match self.place {
            Place::Corner => (wide - part.w - x as f32, tall - part.h - y as f32),
            Place::Top | Place::Stash | Place::Player => (x as f32, y as f32),
        };
        let (left, top) = (part.x - left, part.y - top);
        [left, top, left + wide, top + tall]
    }

    /// From the edges it is held to, across and down.
    fn margins(&self) -> (i32, i32) {
        let (x, y) = self.at;
        let part = self.place.part();
        match self.place {
            Place::Top => (0, 0),
            Place::Corner => (MARGIN - SIDE as i32 - x, MARGIN - y),
            Place::Stash | Place::Player => (
                self.screen.0 / 2 + x - part.w as i32 / 2,
                y - part.h as i32 / 2,
            ),
        }
    }

    fn stand(&mut self) {
        let (x, y) = self.margins();
        match self.place {
            Place::Top => {}
            Place::Corner => self.layer.set_margin(0, x, y, 0),
            Place::Stash | Place::Player => self.layer.set_margin(y, 0, 0, x),
        }
    }
}

fn whole(at: (f32, f32)) -> (i32, i32) {
    (at.0.round() as i32, at.1.round() as i32)
}

fn ask_for_next(layer: &LayerSurface, queue: &QueueHandle<Window>) {
    let surface = layer.wl_surface();
    surface.frame(queue, FrameCallbackData(surface.clone()));
}
