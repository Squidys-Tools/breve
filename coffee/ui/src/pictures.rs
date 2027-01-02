//! Pictures the system gave, as the GPU has them: made once each, and dropped with what they are of.

use std::collections::HashMap;
use std::hash::Hash;

use breve_core::Picture;
use coffee::*;

pub struct Pictures<Of>(HashMap<Of, Held>);

struct Held {
    from: Picture,
    pixels: Pixels,
    /// So few pixels that stretched out they are a blur.
    soft: Pixels,
}

/// How many pixels across a blur is made of.
const SOFT: u32 = 9;

impl<Of> Default for Pictures<Of> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<Of: Hash + Eq + Clone> Pictures<Of> {
    /// Hold these pictures and no others.
    pub fn keep<'a>(&mut self, all: impl Iterator<Item = (&'a Of, &'a Picture)>)
    where
        Of: 'a,
    {
        let mut kept = HashMap::new();
        for (of, picture) in all {
            let held = self.0.remove(of).filter(|held| held.from.is(picture));
            let held = held.unwrap_or_else(|| Held {
                from: picture.clone(),
                pixels: Pixels::new(picture.width, picture.height, 2.0, picture.bgra.to_vec()),
                soft: soften(picture),
            });
            kept.insert(of.clone(), held);
        }
        self.0 = kept;
    }

    pub fn of(&self, of: &Of) -> Option<&Pixels> {
        self.0.get(of).map(|held| &held.pixels)
    }

    pub fn soft(&self, of: &Of) -> Option<&Pixels> {
        self.0.get(of).map(|held| &held.soft)
    }
}

/// Each pixel the middle of the square of the picture it stands for.
fn soften(picture: &Picture) -> Pixels {
    let (width, height) = (picture.width, picture.height);
    let (across, down) = (
        SOFT.min(width),
        (SOFT * height / width.max(1)).clamp(1, height),
    );
    let mut bgra = Vec::with_capacity((across * down * 4) as usize);
    for y in 0..down {
        for x in 0..across {
            let columns = x * width / across..(x + 1) * width / across;
            let rows = y * height / down..(y + 1) * height / down;
            let count = (columns.len() * rows.len()).max(1) as u32;
            let mut sums = [0_u32; 4];
            for row in rows {
                for column in columns.clone() {
                    let at = ((row * width + column) * 4) as usize;
                    for (sum, byte) in sums.iter_mut().zip(&picture.bgra[at..at + 4]) {
                        *sum += u32::from(*byte);
                    }
                }
            }
            bgra.extend(sums.map(|sum| (sum / count) as u8));
        }
    }
    Pixels::new(across, down, 1.0, bgra)
}
