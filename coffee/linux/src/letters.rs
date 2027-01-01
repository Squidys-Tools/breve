//! Lines of words: how big they are, and their pixels on a texture.

use std::cell::LazyCell;
use std::collections::HashMap;
use std::rc::Rc;

use cosmic_text::{FontSystem, SwashCache, SwashContent};
use glow::{Context, NativeTexture};

use crate::atlas::{Atlas, Place};
use crate::faces::{self, Face};
use crate::texture::{Kind, Texture};

/// A line as it lies on its texture, and where that goes from where the line starts, in logical pixels.
#[derive(Clone, Copy, Debug)]
pub struct Line {
    pub texture: NativeTexture,
    pub at: (u32, u32),
    pub size: (u32, u32),
    pub offset: (f32, f32),
    pub covers: (f32, f32),
}

struct Kept {
    line: Line,
    color: bool,
    place: Place,
}

/// The pages of one kind: letters take one byte a pixel, and emoji four.
struct Sheets {
    kind: Kind,
    atlas: Atlas,
    pages: Vec<Texture>,
}

impl Sheets {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            atlas: Atlas::default(),
            pages: Vec::new(),
        }
    }

    fn put(
        &mut self,
        gl: &Rc<Context>,
        size: (u32, u32),
        pixels: &[u8],
    ) -> Option<(Place, NativeTexture)> {
        let (place, side) = self.atlas.take(size.0, size.1);
        if place.page == self.pages.len() {
            match Texture::new(gl, self.kind, (side, side)) {
                Ok(page) => self.pages.push(page),
                Err(error) => {
                    eprintln!("breve: no room for more words: {error}");
                    self.atlas.give_back(place);
                    return None;
                }
            }
        }
        let page = self.pages.get(place.page)?;
        page.write((place.x, place.y), size, pixels);
        Some((place, page.id))
    }
}

pub struct Letters {
    fonts: LazyCell<FontSystem, Box<dyn FnOnce() -> FontSystem>>,
    cache: SwashCache,
    faces: HashMap<String, Face>,
    plain: Sheets,
    color: Sheets,
    lines: HashMap<u32, Kept>,
    last: u32,
}

/// What a line's letters cover together, before they have a texture.
struct Drawn {
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    color: bool,
    pixels: Vec<u8>,
}

impl Letters {
    pub fn new() -> Self {
        Self {
            fonts: LazyCell::new(faces::load()),
            cache: SwashCache::new(),
            faces: HashMap::new(),
            plain: Sheets::new(Kind::Cover),
            color: Sheets::new(Kind::Rgba),
            lines: HashMap::new(),
            last: 0,
        }
    }

    fn face<'a>(
        faces: &'a mut HashMap<String, Face>,
        css: &str,
        fonts: &mut FontSystem,
    ) -> &'a Face {
        if !faces.contains_key(css) {
            faces.insert(css.to_owned(), Face::parse(css, fonts));
        }
        &faces[css]
    }

    /// Its width, how far it reaches above and below where it stands, and the two together.
    pub fn measure(&mut self, words: &str, css: &str, tracking: f32) -> [f32; 4] {
        let face = Self::face(&mut self.faces, css, &mut self.fonts);
        let (ascent, descent) = (face.ascent, face.descent);
        let width = match words {
            "" => 0.0,
            words => {
                let line = face.lay_out(words, tracking, &mut self.fonts);
                let wide = line.layout_runs().next().map_or(0.0, |run| run.line_w);
                (wide - tracking).max(0.0)
            }
        };
        [width, ascent, descent, ascent + descent]
    }

    /// Draw a line at `scale` and give it a number, never 0. A line of nothing but spaces has one and no pixels.
    pub fn set(
        &mut self,
        words: &str,
        css: &str,
        tracking: f32,
        scale: f32,
        gl: Option<&Rc<Context>>,
    ) -> u32 {
        // Coffee keeps a picture's number in 24 bits.
        self.last = self.last % 0xff_ffff + 1;
        while self.lines.contains_key(&self.last) {
            self.last = self.last % 0xff_ffff + 1;
        }
        let id = self.last;
        let (Some(gl), Some(drawn)) = (gl, self.draw(words, css, tracking, scale)) else {
            return id;
        };
        let sheets = match drawn.color {
            true => &mut self.color,
            false => &mut self.plain,
        };
        let size = (drawn.width, drawn.height);
        if let Some((place, texture)) = sheets.put(gl, size, &drawn.pixels) {
            let line = Line {
                texture,
                at: (place.x, place.y),
                size,
                offset: (drawn.left as f32 / scale, drawn.top as f32 / scale),
                covers: (size.0 as f32 / scale, size.1 as f32 / scale),
            };
            let color = drawn.color;
            self.lines.insert(id, Kept { line, color, place });
        }
        id
    }

    pub fn get(&self, id: u32) -> Option<Line> {
        self.lines.get(&id).map(|kept| kept.line)
    }

    pub fn drop_run(&mut self, id: u32) {
        if let Some(kept) = self.lines.remove(&id) {
            match kept.color {
                true => self.color.atlas.give_back(kept.place),
                false => self.plain.atlas.give_back(kept.place),
            }
        }
    }

    fn draw(&mut self, words: &str, css: &str, tracking: f32, scale: f32) -> Option<Drawn> {
        let face = Self::face(&mut self.faces, css, &mut self.fonts);
        let line = face.lay_out(words, tracking, &mut self.fonts);
        let run = line.layout_runs().next()?;
        let mut shapes = Vec::with_capacity(run.glyphs.len());
        for glyph in run.glyphs {
            let at = glyph.physical((0.0, 0.0), scale);
            let image = self.cache.get_image_uncached(&mut self.fonts, at.cache_key);
            if let Some(image) = image.filter(|image| !image.data.is_empty()) {
                let (x, y) = (at.x + image.placement.left, at.y - image.placement.top);
                shapes.push((x, y, image));
            }
        }
        // One clear pixel round the edge, so that a line drawn larger than it is never picks up its neighbour.
        let left = shapes.iter().map(|shape| shape.0).min()? - 1;
        let top = shapes.iter().map(|shape| shape.1).min()? - 1;
        let right = shapes
            .iter()
            .map(|(x, _, image)| x + image.placement.width as i32)
            .max()?
            + 1;
        let bottom = shapes
            .iter()
            .map(|(_, y, image)| y + image.placement.height as i32)
            .max()?
            + 1;
        let (width, height) = ((right - left) as u32, (bottom - top) as u32);
        let color = shapes
            .iter()
            .any(|(_, _, image)| image.content == SwashContent::Color);
        let each = if color { 4 } else { 1 };
        let mut pixels = vec![0_u8; (width * height) as usize * each];
        for (x, y, image) in &shapes {
            let wide = image.placement.width as usize;
            let given = match image.content {
                SwashContent::Mask => 1,
                SwashContent::Color | SwashContent::SubpixelMask => 4,
            };
            for (row, source) in image.data.chunks_exact(wide * given).enumerate() {
                let start = ((y - top) as usize + row) * width as usize + (x - left) as usize;
                let to = pixels[start * each..][..wide * each].chunks_exact_mut(each);
                for (to, from) in to.zip(source.chunks_exact(given)) {
                    lay(to, from);
                }
            }
        }
        Some(Drawn {
            left,
            top,
            width,
            height,
            color,
            pixels,
        })
    }
}

/// Lay one pixel of a letter over what is there. Both are premultiplied; a letter without a colour is white.
fn lay(to: &mut [u8], from: &[u8]) {
    let white;
    let from = match from {
        [cover] => {
            white = [*cover; 4];
            &white[..]
        }
        [red, green, blue, alpha] => {
            let over = |channel: &u8| (u16::from(*channel) * u16::from(*alpha) / 255) as u8;
            white = [over(red), over(green), over(blue), *alpha];
            &white[..]
        }
        _ => return,
    };
    let under = 255 - u16::from(from[3]);
    for (to, from) in to.iter_mut().zip(from) {
        *to = from.saturating_add((u16::from(*to) * under / 255) as u8);
    }
}
