//! The loop that runs breve's windows (`pane`), and what the compositor tells them.
//!
//! It draws when Coffee asks for a frame and the compositor is ready for one, and otherwise sleeps.

use std::rc::Rc;
use std::time::{Duration, Instant};

use breve_core::Keys;
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState};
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
    LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
};
use smithay_client_toolkit::{delegate_dispatch2, delegate_registry, registry_handlers};
use smithay_client_toolkit::seat::relative_pointer::RelativePointerState;
use smithay_client_toolkit::reexports::protocols::wp::relative_pointer::zv1::client::zwp_relative_pointer_v1::ZwpRelativePointerV1;
use wayland_client::globals::{GlobalList, registry_queue_init};
use wayland_client::protocol::wl_keyboard::WlKeyboard;
use wayland_client::protocol::wl_output::{Transform, WlOutput};
use wayland_client::protocol::wl_pointer::WlPointer;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, QueueHandle};

use crate::calls;
use crate::desk;
use crate::egl::Graphics;
use crate::exports;
use crate::failure::Outcome;
use crate::hanging::{self, Wishes};
use crate::input::{Pointing, Presses};
use crate::paint::Painter;
use crate::pane::{Pane, Place};
use crate::pointer::shape;

pub struct Window {
    registry: RegistryState,
    outputs: OutputState,
    seats: SeatState,
    globals: GlobalList,
    compositor: CompositorState,
    layers: LayerShell,
    queue: QueueHandle<Window>,
    timers: LoopHandle<'static, Window>,
    graphics: Rc<Graphics>,
    /// The one at the top first, which is always there.
    panes: Vec<Pane>,
    scale: f32,
    gone: bool,
    wishes: Wishes,
    pointer: Option<WlPointer>,
    /// Says how far the pointer went, whatever is under it.
    relatives: RelativePointerState,
    relative: Option<ZwpRelativePointerV1>,
    pub pointing: Pointing,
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
    let here = (0.0, 0.0);
    let top = Pane::new(
        Place::Top,
        here,
        (0, 0),
        &globals,
        &handle,
        &compositor,
        &layers,
    );
    let graphics = Graphics::new(connection.backend().display_ptr().cast())?;
    let mut window = Window {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &handle),
        seats: SeatState::new(&globals, &handle),
        cursors: CursorShapeManager::bind(&globals, &handle).ok(),
        relatives: RelativePointerState::bind(&globals, &handle),
        relative: None,
        pointing: Pointing::default(),
        timers: events.handle(),
        graphics: Rc::new(graphics),
        panes: vec![top],
        globals,
        compositor,
        layers,
        queue: handle,
        scale: 1.0,
        gone: false,
        wishes: Wishes::default(),
        pointer: None,
        cursor: None,
        entered: None,
        cursor_is: String::new(),
        keyboard: None,
        modifiers: Modifiers::default(),
        presses: Presses::default(),
    };
    while !window.panes.iter().all(|pane| pane.placed) {
        events.dispatch(None, &mut window)?;
    }
    window.fill()?;
    let painter = Painter::new(window.graphics.gl())?;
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
    /// Coffee wants a frame, and every window has shown the last one.
    fn may_draw(&self) -> bool {
        let ready = self.panes.iter().all(|pane| !pane.waiting);
        ready && desk::with(|desk| desk.wants_frame)
    }

    fn draw(&mut self) -> Outcome<()> {
        let now = desk::with(|desk| {
            desk.wants_frame = false;
            desk.now()
        });
        exports::frame(now);
        self.follow_wishes()?;
        for pane in &mut self.panes {
            pane.show(&self.queue, self.scale)?;
        }
        // Where nothing changed, the next frame still comes no sooner than the screen's.
        if self.may_draw()
            && let Some(top) = self.panes.first_mut()
        {
            top.wait(&self.queue);
        }
        Ok(())
    }

    /// Give their pixels to the windows that have been placed.
    fn fill(&mut self) -> Outcome<()> {
        for pane in self.panes.iter_mut().filter(|pane| pane.placed) {
            pane.fill(&self.graphics, self.scale)?;
        }
        Ok(())
    }

    /// Have windows, presses and keys be where breve now wants them.
    fn follow_wishes(&mut self) -> Outcome<()> {
        let wishes = Rc::clone(&self.wishes.panes);
        let wishes = wishes.borrow();
        self.panes
            .retain(|pane| wishes.iter().any(|(place, _)| *place == pane.place));
        for (place, wish) in wishes.iter() {
            if self.panes.iter().all(|pane| pane.place != *place) {
                self.panes.push(Pane::new(
                    *place,
                    wish.at,
                    self.screen(),
                    &self.globals,
                    &self.queue,
                    &self.compositor,
                    &self.layers,
                ));
            }
        }
        self.fill()?;
        let keys = match self.wishes.keys.get() {
            Keys::None => None,
            Keys::Palette => Some(Place::Top),
            Keys::Corner => Some(Place::Corner),
            Keys::Stash => Some(Place::Stash),
        };
        for (place, wish) in wishes.iter() {
            let pane = self.panes.iter_mut().find(|pane| pane.place == *place);
            if let Some(pane) = pane {
                pane.hold(&wish.held, &self.compositor)?;
                pane.put(wish.at);
                pane.take_keys(keys == Some(*place), wish.typed);
            }
        }
        Ok(())
    }

    /// How large the screen is, in points.
    fn screen(&self) -> (i32, i32) {
        let screen = self.outputs.outputs().next();
        let size = screen.and_then(|screen| self.outputs.info(&screen)?.logical_size);
        size.unwrap_or((1920, 1080))
    }

    pub fn scale_to(&mut self, scale: f32) {
        if scale > 0.0 && scale != self.scale {
            self.scale = scale;
            self.resized();
        }
    }

    fn resized(&mut self) {
        for pane in &mut self.panes {
            pane.resize(self.scale);
        }
        exports::resize(hanging::SIZE.0, hanging::SIZE.1, self.scale);
    }

    fn pane(&mut self, surface: &WlSurface) -> Option<&mut Pane> {
        (self.panes.iter_mut()).find(|pane| pane.surface() == surface)
    }

    /// Where on Coffee's canvas the top left of this window is.
    pub fn corner_of(&mut self, surface: &WlSurface) -> Option<(f32, f32)> {
        let part = self.pane(surface)?.place.part();
        Some((part.x, part.y))
    }

    /// The button is down on a window that may move meanwhile, where compositors differ on what they call the pointer's
    /// place in it. It gives the screen's edges, which are as far as the pointer goes.
    pub fn may_move(&mut self, surface: &WlSurface) -> Option<[f32; 4]> {
        self.relative.as_ref()?;
        let pane = self.pane(surface)?;
        (pane.place != Place::Top).then(|| pane.edges())
    }

    /// The keyboard has come to a window of breve's.
    pub fn has_keys(&mut self, surface: &WlSurface) -> bool {
        let pane = self.pane(surface);
        pane.map(Pane::has_keys).is_some()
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
        if self.panes.iter().all(|pane| !pane.has_own_scale()) {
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

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &WlSurface, _: u32) {
        if let Some(pane) = self.pane(surface) {
            pane.waiting = false;
        }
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
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        let pane = self.pane(layer.wl_surface());
        self.gone |= pane.is_some_and(|pane| pane.place == Place::Top);
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        _: LayerSurfaceConfigure,
        _: u32,
    ) {
        let Some(pane) = self.pane(layer.wl_surface()) else {
            return;
        };
        if !std::mem::replace(&mut pane.placed, true) {
            // It has been drawn for, and not yet on.
            desk::with(|desk| desk.wants_frame = true);
        }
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
                        // A compositor without it has panels that stay where they are.
                        let relative = self.relatives.get_relative_pointer(&pointer, queue);
                        self.relative = relative.ok();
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
