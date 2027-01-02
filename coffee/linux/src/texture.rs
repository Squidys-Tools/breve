//! Pictures on the graphics card.

use std::rc::Rc;

use glow::{Context, HasContext, NativeTexture, PixelUnpackData};

use crate::failure::Outcome;

/// What a texture's bytes are. The shaders read each as premultiplied red, green, blue and alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One byte a pixel: how much of it is covered.
    Cover,
    Rgba,
    Bgra,
    /// Coffee's table of what to draw: numbers, not colours.
    Table,
}

impl Kind {
    /// How it is kept, how it is handed over, and what of.
    fn formats(self) -> (u32, u32, u32) {
        match self {
            Kind::Cover => (glow::R8, glow::RED, glow::UNSIGNED_BYTE),
            Kind::Rgba | Kind::Bgra => (glow::RGBA8, glow::RGBA, glow::UNSIGNED_BYTE),
            Kind::Table => (glow::RGBA32F, glow::RGBA, glow::FLOAT),
        }
    }

    /// Which stored channel each of red, green, blue and alpha is read from.
    fn channels(self) -> [u32; 4] {
        match self {
            Kind::Cover => [glow::RED; 4],
            Kind::Rgba | Kind::Table => [glow::RED, glow::GREEN, glow::BLUE, glow::ALPHA],
            Kind::Bgra => [glow::BLUE, glow::GREEN, glow::RED, glow::ALPHA],
        }
    }
}

pub struct Texture {
    gl: Rc<Context>,
    pub id: NativeTexture,
    pub kind: Kind,
    pub size: (u32, u32),
    /// Differs where the pixels do.
    pub version: u64,
}

/// The unit everything but the table is bound to.
pub const PICTURES: u32 = glow::TEXTURE1;

impl Texture {
    pub fn new(gl: &Rc<Context>, kind: Kind, size: (u32, u32)) -> Outcome<Self> {
        let (kept, given, of) = kind.formats();
        let filter = match kind {
            Kind::Table => glow::NEAREST,
            Kind::Cover | Kind::Rgba | Kind::Bgra => glow::LINEAR,
        };
        // SAFETY: the context is current on this thread, the only one there is.
        let id = unsafe {
            let id = gl.create_texture()?;
            gl.active_texture(PICTURES);
            gl.bind_texture(glow::TEXTURE_2D, Some(id));
            let set = |what, to: u32| gl.tex_parameter_i32(glow::TEXTURE_2D, what, to as i32);
            set(glow::TEXTURE_MIN_FILTER, filter);
            set(glow::TEXTURE_MAG_FILTER, filter);
            set(glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE);
            set(glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE);
            let [red, green, blue, alpha] = kind.channels();
            set(glow::TEXTURE_SWIZZLE_R, red);
            set(glow::TEXTURE_SWIZZLE_G, green);
            set(glow::TEXTURE_SWIZZLE_B, blue);
            set(glow::TEXTURE_SWIZZLE_A, alpha);
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                kept as i32,
                size.0 as i32,
                size.1 as i32,
                0,
                given,
                of,
                PixelUnpackData::Slice(None),
            );
            id
        };
        Ok(Self {
            gl: Rc::clone(gl),
            id,
            kind,
            size,
            version: 0,
        })
    }

    /// Put `pixels`, rows from the top with no gaps, where `at` says.
    pub fn write(&self, at: (u32, u32), size: (u32, u32), pixels: &[u8]) {
        let (_, given, of) = self.kind.formats();
        // SAFETY: as in `new`, and the rows are packed as tightly as they are said to be.
        unsafe {
            self.gl.active_texture(PICTURES);
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.id));
            self.gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            self.gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                at.0 as i32,
                at.1 as i32,
                size.0 as i32,
                size.1 as i32,
                given,
                of,
                PixelUnpackData::Slice(Some(pixels)),
            );
        }
    }
}

impl Drop for Texture {
    fn drop(&mut self) {
        // SAFETY: as in `new`.
        unsafe { self.gl.delete_texture(self.id) };
    }
}
