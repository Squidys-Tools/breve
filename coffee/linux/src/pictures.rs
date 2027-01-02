//! The pictures Coffee hands over, and the filled shapes it sends afresh with every frame.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use glow::Context;

use crate::texture::{Kind, Texture};

/// Coffee numbers its shapes from here up. Each is white, as covered as its alpha says.
const SHAPES: u32 = 1 << 23;

#[derive(Default)]
pub struct Pictures {
    kept: HashMap<u32, Texture>,
    /// Shapes of the frame before, whose textures this one's are likely to fit.
    spare: HashMap<u32, Texture>,
}

impl Pictures {
    pub fn get(&self, id: u32) -> Option<&Texture> {
        self.kept.get(&id)
    }

    pub fn keep(&mut self, gl: &Rc<Context>, id: u32, size: (u32, u32), bgra: &[u8]) {
        let is_shape = id >= SHAPES;
        let (kind, cover) = match is_shape {
            true => (
                Kind::Cover,
                bgra.iter().skip(3).step_by(4).copied().collect(),
            ),
            false => (Kind::Bgra, Vec::new()),
        };
        let pixels = if is_shape { &cover } else { bgra };
        let mut hasher = DefaultHasher::new();
        pixels.hash(&mut hasher);
        let version = hasher.finish();
        let fits = self.spare.remove(&id).filter(|old| old.size == size);
        let mut texture = match fits.map_or_else(|| Texture::new(gl, kind, size), Ok) {
            Ok(texture) => texture,
            Err(error) => {
                eprintln!("breve: no room for a picture: {error}");
                return;
            }
        };
        // An icon that stands still is the same shape every frame.
        if texture.version != version {
            texture.write((0, 0), size, pixels);
            texture.version = version;
        }
        self.kept.insert(id, texture);
    }

    pub fn drop(&mut self, id: u32) {
        if let Some(texture) = self.kept.remove(&id)
            && id >= SHAPES
        {
            self.spare.insert(id, texture);
        }
    }
}
