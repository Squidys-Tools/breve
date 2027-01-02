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

/// The one context, which draws on every window.
pub struct Graphics {
    egl: Egl,
    display: egl::Display,
    config: egl::Config,
    context: egl::Context,
}

/// A window's own pixels.
pub struct Canvas {
    graphics: Rc<Graphics>,
    surface: egl::Surface,
    window: WlEglSurface,
}

impl Graphics {
    pub fn new(connection: *mut c_void) -> Outcome<Self> {
        // SAFETY: the library is the system's libEGL, and the connection is live and outlasts this.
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
            Ok(Self {
                egl,
                display,
                config,
                context,
            })
        }
    }

    /// What draws, once some canvas is in use.
    pub fn gl(&self) -> Rc<Context> {
        // SAFETY: the functions are this context's, which is the only one there ever is.
        Rc::new(unsafe {
            Context::from_loader_function(|name| {
                (self.egl.get_proc_address(name))
                    .map_or(std::ptr::null(), |function| function as *const c_void)
            })
        })
    }
}

impl Canvas {
    /// A canvas of `size` pixels on `surface`, in use from now on.
    pub fn new(graphics: &Rc<Graphics>, surface: &WlSurface, size: (u32, u32)) -> Outcome<Self> {
        let window = WlEglSurface::new(surface.id(), size.0 as i32, size.1 as i32)?;
        let Graphics {
            egl,
            display,
            config,
            ..
        } = &**graphics;
        // SAFETY: the surface is live, and whoever holds this canvas lets go of it first.
        let surface =
            unsafe { egl.create_window_surface(*display, *config, window.ptr().cast_mut(), None)? };
        let canvas = Self {
            graphics: Rc::clone(graphics),
            surface,
            window,
        };
        canvas.draw_here()?;
        // A window asks the compositor itself when to draw, so a swap never waits.
        canvas.graphics.egl.swap_interval(*display, 0)?;
        Ok(canvas)
    }

    /// Have what is drawn next go here.
    pub fn draw_here(&self) -> Outcome<()> {
        let Graphics {
            egl,
            display,
            context,
            ..
        } = &*self.graphics;
        let here = Some(self.surface);
        Ok(egl.make_current(*display, here, here, Some(*context))?)
    }

    pub fn resize(&self, size: (u32, u32)) {
        self.window.resize(size.0 as i32, size.1 as i32, 0, 0);
    }

    /// Show what was drawn. This commits the surface.
    pub fn show(&self) -> Outcome<()> {
        let Graphics { egl, display, .. } = &*self.graphics;
        Ok(egl.swap_buffers(*display, self.surface)?)
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        let Graphics { egl, display, .. } = &*self.graphics;
        if let Err(error) = egl.destroy_surface(*display, self.surface) {
            eprintln!("breve: a window's pixels were not let go: {error}");
        }
    }
}
