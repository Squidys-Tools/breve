//! OpenGL ES on a Wayland surface, through the system's own libEGL.

use std::ffi::c_void;
use std::rc::Rc;

use glow::Context;
use khronos_egl as egl;
use wayland_client::Proxy;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_egl::WlEglSurface;

use crate::failure::Outcome;

type Egl = egl::DynamicInstance<egl::EGL1_5>;

const WAYLAND: egl::Enum = 0x31D8;
const COLORS: [egl::Int; 13] = [
    egl::SURFACE_TYPE,
    egl::WINDOW_BIT,
    egl::RENDERABLE_TYPE,
    egl::OPENGL_ES3_BIT,
    egl::RED_SIZE,
    8,
    egl::GREEN_SIZE,
    8,
    egl::BLUE_SIZE,
    8,
    egl::ALPHA_SIZE,
    8,
    egl::NONE,
];

pub struct Canvas {
    egl: Egl,
    display: egl::Display,
    surface: egl::Surface,
    window: WlEglSurface,
}

impl Canvas {
    /// A canvas of `size` pixels on `surface`, made current for good on this thread.
    pub fn new(
        connection: *mut c_void,
        surface: &WlSurface,
        size: (u32, u32),
    ) -> Outcome<(Self, Rc<Context>)> {
        let window = WlEglSurface::new(surface.id(), size.0 as i32, size.1 as i32)?;
        // SAFETY: the library is the system's libEGL, the connection and the surface are live, and both outlast the canvas.
        unsafe {
            let egl = Egl::load_required()?;
            let display = egl.get_platform_display(WAYLAND, connection, &[egl::ATTRIB_NONE])?;
            egl.initialize(display)?;
            egl.bind_api(egl::OPENGL_ES_API)?;
            let config = egl
                .choose_first_config(display, &COLORS)?
                .ok_or("no see-through colours to draw in")?;
            let version = [egl::CONTEXT_MAJOR_VERSION, 3, egl::NONE];
            let context = egl.create_context(display, config, None, &version)?;
            let surface =
                egl.create_window_surface(display, config, window.ptr().cast_mut(), None)?;
            egl.make_current(display, Some(surface), Some(surface), Some(context))?;
            // The window asks the compositor itself when to draw, so a swap never waits.
            egl.swap_interval(display, 0)?;
            let gl = Context::from_loader_function(|name| {
                egl.get_proc_address(name)
                    .map_or(std::ptr::null(), |function| function as *const c_void)
            });
            let canvas = Self {
                egl,
                display,
                surface,
                window,
            };
            Ok((canvas, Rc::new(gl)))
        }
    }

    pub fn resize(&self, size: (u32, u32)) {
        self.window.resize(size.0 as i32, size.1 as i32, 0, 0);
    }

    /// Show what was drawn. This commits the surface.
    pub fn show(&self) -> Outcome<()> {
        Ok(self.egl.swap_buffers(self.display, self.surface)?)
    }
}
