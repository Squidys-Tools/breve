//! Pictures the system gave, as the GPU has them: made once each, and dropped with what they are of.

use std::collections::HashMap;
use std::hash::Hash;

use breve_core::Picture;
use coffee::*;

pub struct Pictures<Of>(HashMap<Of, (Picture, Pixels)>);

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
            let held = self.0.remove(of).filter(|(held, _)| held.is(picture));
            let held = held.unwrap_or_else(|| {
                let pixels = Pixels::new(picture.width, picture.height, 2.0, picture.bgra.to_vec());
                (picture.clone(), pixels)
            });
            kept.insert(of.clone(), held);
        }
        self.0 = kept;
    }

    pub fn of(&self, of: &Of) -> Option<&Pixels> {
        self.0.get(of).map(|(_, pixels)| pixels)
    }
}
