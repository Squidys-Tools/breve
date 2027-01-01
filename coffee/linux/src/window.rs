//! breve's window: a layer surface hanging from the screen's top edge, and the loop that runs it.
//!
//! It draws when Coffee asks for a frame and the compositor is ready for one, and otherwise sleeps.

use std::time::{Duration, Instant};

use smithay_client_toolkit::compositor::{
    CompositorHandler, CompositorState, FrameCallbackData, Region,
};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::calloop::generic::Generic;
use smithay_client_toolkit::reexports::calloop::{
    EventLoop, Interest, LoopHandle, Mode, PostAction,
};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::reexports::protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::WpCursorShapeDeviceV1;
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::keyboard::Modifiers;
use smithay_client_toolkit::seat::pointer::cursor_shape::CursorShapeManager;
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::{delegate_dispatch2, delegate_registry, registry_handlers};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_keyboard::WlKeyboard;
use wayland_client::protocol::wl_output::{Transform, WlOutput};
use wayland_client::protocol::wl_pointer::WlPointer;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, QueueHandle};

use crate::calls;
use crate::desk;
use crate::egl::Canvas;
use crate::exports;
use crate::failure::Outcome;
use crate::hanging::{self, SIZE, Wishes};
use crate::input::Presses;
use crate::paint::Painter;
use crate::pointer::shape;
use crate::scaling::Scaling;

/// A whole pixel of the window that presses go to: left, top, width and height.
type Held = Vec<(i32, i32, i32, i32)>;

pub struct Window {
    registry: RegistryState,
    outputs: OutputState,
    seats: SeatState,
    compositor: CompositorState,
    queue: QueueHandle<Window>,
    timers: LoopHandle<'static, Window>,
    pub layer: LayerSurface,
    scaling: Option<Scaling>,
    canvas: Option<Canvas>,
    scale: f32,
    /// The compositor has said where the window is, so it may be drawn.
    placed: bool,
    /// A frame was shown, and the next has to wait until the compositor asks.
    waiting: bool,
    gone: bool,
    wishes: Wishes,
    held: Held,
    has_keys: bool,
    pointer: Option<WlPointer>,
    cursors: Option<CursorShapeManager>,
    cursor: Option<WpCursorShapeDeviceV1>,
    /// The pointer's last arrival, which a change of its shape has to name, and the shape it has.
    entered: Option<u32>,
    cursor_is: String,
    keyboard: Option<WlKeyboard>,
    pub modifiers: Modifiers,
    pub presses: Presses,
}

pub fn run() -> Outcome<()> {
    desk::start();
    let connection = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init::<Window>(&connection)?;
    let handle = queue.handle();
    let mut events: EventLoop<'static, Window> = EventLoop::try_new()?;
    WaylandSource::new(connection.clone(), queue).insert(events.handle())?;

    let calls = Generic::new(calls::listen()?, Interest::READ, Mode::Level);
    events.handle().insert_source(calls, |_, listener, _| {
        if let Some(words) = calls::hear(listener) {
            hanging::call(words);
        }
        Ok(PostAction::Continue)
    })?;

    let compositor = CompositorState::bind(&globals, &handle)?;
    let layers = LayerShell::bind(&globals, &handle)?;
    let surface = compositor.create_surface(&handle);
    let layer = layers.create_layer_surface(&handle, surface, Layer::Overlay, Some("breve"), None);
    layer.set_anchor(Anchor::TOP);
    layer.set_size(SIZE.0 as u32, SIZE.1 as u32);
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    let scaling = Scaling::new(&globals, &handle, layer.wl_surface());
    layer.commit();

    let mut window = Window {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &handle),
        seats: SeatState::new(&globals, &handle),
        compositor,
        timers: events.handle(),
        cursors: CursorShapeManager::bind(&globals, &handle).ok(),
        queue: handle,
        layer,
        scaling,
        canvas: None,
        scale: 1.0,
        placed: false,
        waiting: false,
        gone: false,
        wishes: Wishes::default(),
        held: Held::new(),
        has_keys: false,
        pointer: None,
        cursor: None,
        entered: None,
        cursor_is: String::new(),
        keyboard: None,
        modifiers: Modifiers::default(),
        presses: Presses::default(),
    };
    while !window.placed {
        events.dispatch(None, &mut window)?;
    }
    let (canvas, gl) = Canvas::new(
        connection.backend().display_ptr().cast(),
        window.layer.wl_surface(),
        window.pixels(),
    )?;
    window.canvas = Some(canvas);
    let painter = Painter::new(gl, window.pixels())?;
    desk::with(|desk| desk.painter = Some(painter));
    hanging::hang(window.wishes.clone());
    window.resized();

    while !window.gone {
        let sleep = desk::with(|desk| {
            desk.next_timer()
                .map(|at| at.saturating_duration_since(Instant::now()))
        });
        let drawing = window.may_draw();
        events.dispatch(
            if drawing { Some(Duration::ZERO) } else { sleep },
            &mut window,
        )?;
        for token in desk::with(|desk| desk.due()) {
            exports::timer(token);
        }
        if window.may_draw() {
            window.draw()?;
        }
        window.follow_cursor();
    }
    Ok(())
}

impl Window {
    fn pixels(&self) -> (u32, u32) {
        let pixels = |length: f32| (length * self.scale).round().max(1.0) as u32;
        (pixels(SIZE.0), pixels(SIZE.1))
    }

    fn may_draw(&self) -> bool {
        self.placed && !self.waiting && desk::with(|desk| desk.wants_frame)
    }

    fn draw(&mut self) -> Outcome<()> {
        let now = desk::with(|desk| {
            desk.wants_frame = false;
            desk.now()
        });
        exports::frame(now);
        self.follow_wishes();
        let surface = self.layer.wl_surface();
        surface.frame(&self.queue, FrameCallbackData(surface.clone()));
        self.waiting = true;
        match &self.canvas {
            Some(canvas) => canvas.show(),
            None => Ok(()),
        }
    }

    /// Have presses and keys go where breve now wants them. It takes with the frame that is shown next.
    fn follow_wishes(&mut self) {
        let held: Held = (self.wishes.held.borrow().iter())
            .map(|rect| {
                let (left, right) = (rect.x.floor(), (rect.x + rect.w).ceil());
                let (top, bottom) = (rect.y.floor(), (rect.y + rect.h).ceil());
                let size = ((right - left) as i32, (bottom - top) as i32);
                (left as i32, top as i32, size.0, size.1)
            })
            .collect();
        if held != self.held {
            match Region::new(&self.compositor) {
                Ok(region) => {
                    for &(x, y, width, height) in &held {
                        region.add(x, y, width, height);
                    }
                    let surface = self.layer.wl_surface();
                    surface.set_input_region(Some(region.wl_region()));
                    self.held = held;
                }
                Err(error) => eprintln!("breve: where it takes clicks did not change: {error}"),
            }
        }
        let keys = self.wishes.keys.get();
        if keys != self.has_keys {
            self.has_keys = keys;
            self.layer.set_keyboard_interactivity(match keys {
                true => KeyboardInteractivity::Exclusive,
                false => KeyboardInteractivity::None,
            });
        }
    }

    pub fn scale_to(&mut self, scale: f32) {
        if scale > 0.0 && scale != self.scale {
            self.scale = scale;
            self.resized();
        }
    }

    fn resized(&self) {
        let Some(canvas) = &self.canvas else {
            return;
        };
        let pixels = self.pixels();
        canvas.resize(pixels);
        match &self.scaling {
            Some(scaling) => scaling.show_at(SIZE),
            None => self.layer.wl_surface().set_buffer_scale(self.scale as i32),
        }
        desk::with(|desk| {
            if let Some(painter) = &mut desk.painter {
                painter.size = pixels;
            }
        });
        exports::resize(SIZE.0, SIZE.1, self.scale);
    }

    pub fn entered(&mut self, serial: u32) {
        self.entered = Some(serial);
        self.cursor_is.clear();
    }

    fn follow_cursor(&mut self) {
        let (Some(serial), Some(cursor)) = (self.entered, &self.cursor) else {
            return;
        };
        desk::with(|desk| {
            if desk.cursor != self.cursor_is {
                desk.cursor.clone_into(&mut self.cursor_is);
                cursor.set_shape(serial, shape(&desk.cursor));
            }
        });
    }
}

impl CompositorHandler for Window {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        scale: i32,
    ) {
        if self.scaling.is_none() {
            self.scale_to(scale as f32);
        }
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: Transform,
    ) {
    }

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: u32) {
        self.waiting = false;
    }

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
}

impl LayerShellHandler for Window {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.gone = true;
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &LayerSurface,
        _: LayerSurfaceConfigure,
        _: u32,
    ) {
        self.placed = true;
    }
}

impl SeatHandler for Window {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}

    fn new_capability(
        &mut self,
        _: &Connection,
        queue: &QueueHandle<Self>,
        seat: WlSeat,
        capability: Capability,
    ) {
        match capability {
            Capability::Pointer if self.pointer.is_none() => {
                match self.seats.get_pointer(queue, &seat) {
                    Ok(pointer) => {
                        let cursors = self.cursors.as_ref();
                        self.cursor =
                            cursors.map(|cursors| cursors.get_shape_device(&pointer, queue));
                        self.pointer = Some(pointer);
                    }
                    Err(error) => eprintln!("breve: no pointer: {error}"),
                }
            }
            Capability::Keyboard if self.keyboard.is_none() => {
                let repeat = Box::new(|window: &mut Window, _: &WlKeyboard, event| {
                    window.key(&event, true, true);
                });
                let handle = self.timers.clone();
                match (self.seats).get_keyboard_with_repeat(queue, &seat, None, handle, repeat) {
                    Ok(keyboard) => self.keyboard = Some(keyboard),
                    Err(error) => eprintln!("breve: no keyboard: {error}"),
                }
            }
            _ => {}
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: WlSeat,
        capability: Capability,
    ) {
        match capability {
            Capability::Pointer => {
                self.entered = None;
                if let Some(cursor) = self.cursor.take() {
                    cursor.destroy();
                }
                if let Some(pointer) = self.pointer.take() {
                    pointer.release();
                }
            }
            Capability::Keyboard => {
                if let Some(keyboard) = self.keyboard.take() {
                    keyboard.release();
                }
            }
            _ => {}
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
}

impl OutputHandler for Window {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
}

impl ProvidesRegistryState for Window {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }

    registry_handlers![OutputState, SeatState];
}

delegate_dispatch2!(Window);
delegate_registry!(Window);
