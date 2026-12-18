//! What the lens does with what is behind the glass. Each [`Model`] is its own kind of glass,
//! drawn by its own code in the lens shaders; [`Optics`] adds the grading they share.

/// The kind of glass the lens draws. Lengths are logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Model {
    /// A flat face with a soft round bevel that pushes what is behind outward along the edge:
    /// breve's own glass.
    Bevel {
        /// How far in from the edge the bevel curves.
        width: f32,
        /// How far the very edge bends what is behind it.
        strength: f32,
        /// The power of the bevel's depth: lower bends from further in.
        profile: f32,
        /// How round the bevel's corners are, as a share of its width.
        soften: f32,
    },
    /// A thick slab whose edge rounds over in a quarter circle, sitting `depth` above the
    /// screen. Light is refracted into the slab and out of its flat back by Snell's law, a
    /// little differently for each colour, and dimmed by how far it travels through the glass.
    /// The rounded edge magnifies what is behind and turns it over, so stripes fold.
    Slab {
        thickness: f32,
        depth: f32,
        /// The refractive index.
        ior: f32,
        /// How much light the glass takes in per pixel it travels through.
        absorb: f32,
    },
    /// A soft cushion of milky glass: refracted once, then scattered inside, so it blurs more
    /// where it is thicker and what it scatters comes out pale. A gloss lights its curve.
    Milk {
        thickness: f32,
        depth: f32,
        ior: f32,
        /// How much of the light the glass scatters, per its thickness.
        scatter: f32,
    },
    /// A rolled edge that mirrors: within `band` of the edge the glass shows what lies just
    /// past the band, turned over, so stripes fold into sharp Vs along a crease; beyond it the
    /// face magnifies. Bright light gathers along the crease.
    Fold {
        band: f32,
        magnify: f32,
        /// How much the glass brightens what it shows, keeping highlights from clipping.
        exposure: f32,
    },
    /// Dichroic glass: a cushion with a thin coating on it. The coating reflects some colours
    /// and passes the rest, and which depends on its thickness and the angle, so the glass
    /// shifts colour across its curve.
    Film {
        thickness: f32,
        depth: f32,
        ior: f32,
        /// The coating's thickness, in nanometres.
        coating: f32,
    },
}

impl Model {
    /// Its number in the lens shaders.
    pub fn index(self) -> f32 {
        match self {
            Model::Bevel { .. } => 0.0,
            Model::Slab { .. } => 1.0,
            Model::Milk { .. } => 2.0,
            Model::Fold { .. } => 3.0,
            Model::Film { .. } => 4.0,
        }
    }

    /// Its own four numbers, in the order each shader reads them.
    pub fn form(self) -> [f32; 4] {
        match self {
            Model::Bevel {
                width,
                strength,
                profile,
                soften,
            } => [width, strength, profile, soften],
            Model::Slab {
                thickness,
                depth,
                ior,
                absorb,
            } => [thickness, depth, ior, absorb],
            Model::Milk {
                thickness,
                depth,
                ior,
                scatter,
            } => [thickness, depth, ior, scatter],
            Model::Fold {
                band,
                magnify,
                exposure,
            } => [band, magnify, exposure, 0.0],
            Model::Film {
                thickness,
                depth,
                ior,
                coating,
            } => [thickness, depth, ior, coating],
        }
    }

    /// How far outside the glass the lens reads what is behind, in logical pixels. Only the
    /// bevel pushes outward; the others read from within.
    pub fn reach(self) -> f32 {
        match self {
            Model::Bevel { strength, .. } => strength,
            _ => 0.0,
        }
    }
}

/// The glass and how it grades what it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Optics {
    pub model: Model,
    /// The colour split: a share of the bend for the bevel, of the index for the slab, of the
    /// band for the fold.
    pub dispersion: f32,
    /// A multiple of the *Glass* setting's blur.
    pub blur: f32,
    pub saturation: f32,
    /// How far what is behind is paled toward white, more where it is bright.
    pub haze: f32,
    /// Light off the surface: the bevel's lit rim, the slab's reflection, the cushion's gloss,
    /// the fold's crease, the coating's colour.
    pub rim_light: f32,
    /// The bevel's darker inner rim on the far side.
    pub rim_shade: f32,
    /// Light the bevel focuses along an edge facing down.
    pub glow: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_model_has_its_own_index_and_only_the_bevel_reads_outside() {
        let models = [
            Model::Bevel {
                width: 1.0,
                strength: 2.0,
                profile: 3.0,
                soften: 4.0,
            },
            Model::Slab {
                thickness: 1.0,
                depth: 2.0,
                ior: 3.0,
                absorb: 4.0,
            },
            Model::Milk {
                thickness: 1.0,
                depth: 2.0,
                ior: 3.0,
                scatter: 4.0,
            },
            Model::Fold {
                band: 1.0,
                magnify: 2.0,
                exposure: 3.0,
            },
            Model::Film {
                thickness: 1.0,
                depth: 2.0,
                ior: 3.0,
                coating: 4.0,
            },
        ];
        for (at, model) in models.into_iter().enumerate() {
            assert_eq!(model.index(), at as f32);
            assert_eq!(model.form()[0], 1.0);
        }
        assert_eq!(models[0].reach(), 2.0);
        assert!(models[1..].iter().all(|model| model.reach() == 0.0));
    }
}
