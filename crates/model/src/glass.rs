//! The glass every panel shares: how heavy it is (the *Glass* setting), and how often a live
//! glass redraws.

use super::float::Rect;

/// How much the glass hides what is behind it. Every pane, lens and fill reads it from here, so
/// they all match.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Material {
    /// Light: what is behind stays recognisable.
    #[default]
    Clear,
    /// Heavier blur under a denser tint, so text over a busy background stays legible.
    Frosted,
}

impl Material {
    pub const ALL: [Material; 2] = [Material::Clear, Material::Frosted];

    /// The blur's standard deviation, in logical pixels.
    pub fn blur(self) -> f32 {
        match self {
            Material::Clear => 4.0,
            Material::Frosted => 12.0,
        }
    }

    /// The page capsule's: clear enough to make out what its rim bends.
    pub fn capsule_blur(self) -> f32 {
        match self {
            Material::Clear => 0.7,
            Material::Frosted => 6.0,
        }
    }

    /// A lens's: a clear `panel`'s is lighter than the notch's, but not so light that what is behind
    /// is read along with its titles.
    pub fn lens_blur(self, panel: bool) -> f32 {
        match self {
            Material::Clear if panel => 2.0,
            Material::Clear | Material::Frosted => self.blur(),
        }
    }

    /// A tint (0xRRGGBBAA) as this material draws it: frosted takes it part of the way to opaque.
    pub fn tint(self, rgba: u32) -> u32 {
        match self {
            Material::Clear => rgba,
            Material::Frosted => {
                let alpha = (rgba & 0xff) as f32;
                let denser = alpha + (255.0 - alpha) * FROST;
                (rgba & 0xffffff00) | denser.round() as u32
            }
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Material::Clear => "Clear",
            Material::Frosted => "Frosted",
        }
    }
}

/// How much of the way to opaque frosted glass takes a tint.
const FROST: f32 = 0.35;

/// Clean frames at full rate before a live glass slows down: about half a second at 30.
const SETTLE: u32 = 12;
/// While slowed, every this many clean frames is drawn anyway, in case a change went unreported.
const REFRESH: u32 = 5;

/// A live glass's pace: it follows what is behind at full rate while that changes, and slowly
/// once it has held still, redrawing only frames that changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pace {
    /// Frames in a row that reported no change.
    clean: u32,
}

/// What to do with a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// Copy it in and redraw.
    pub draw: bool,
    /// The rate changes: [`Pace::is_still`] says to which.
    pub repace: bool,
}

impl Pace {
    /// A frame arrived; `dirty` if anything in it changed, or if that can't be told.
    pub fn frame(&mut self, dirty: bool) -> Step {
        if dirty {
            let repace = self.is_still();
            self.clean = 0;
            return Step { draw: true, repace };
        }
        self.clean = self.clean.saturating_add(1);
        Step {
            draw: self.clean > SETTLE && (self.clean - SETTLE).is_multiple_of(REFRESH),
            repace: self.clean == SETTLE,
        }
    }

    /// Whether what is behind has held still long enough to follow it slowly.
    pub fn is_still(&self) -> bool {
        self.clean >= SETTLE
    }
}

/// A rounded box as whole rectangles, for a blur that takes its shape as those: every pixel in
/// them is wholly inside the box, so no blur shows past its smooth edge. Rows of one width are one
/// rectangle.
pub fn rows(at: (f32, f32), size: (f32, f32), radius: f32) -> Vec<Rect> {
    let (right, bottom) = (at.0 + size.0, at.1 + size.1);
    let radius = radius.min(size.0 / 2.0).min(size.1 / 2.0).max(0.0);
    let mut rows: Vec<Rect> = Vec::new();
    for top in at.1.ceil() as i32..bottom.floor() as i32 {
        // How far the row's narrower edge is into a corner's curve.
        let above = at.1 + radius - top as f32;
        let below = (top + 1) as f32 - (bottom - radius);
        let into = above.max(below).clamp(0.0, radius);
        let inset = radius - (radius * radius - into * into).sqrt();
        let row = Rect {
            left: (at.0 + inset).ceil() as i32,
            top,
            right: (right - inset).floor() as i32,
            bottom: top + 1,
        };
        if row.left >= row.right {
            continue;
        }
        match rows.last_mut() {
            Some(last) if (last.left, last.right) == (row.left, row.right) => {
                last.bottom = row.bottom;
            }
            Some(_) | None => rows.push(row),
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rounded_box_in_rows_stays_inside_its_corners() {
        let rows = rows((10.0, 0.0), (100.0, 60.0), 20.0);
        let widest = rows.iter().max_by_key(|row| row.right - row.left);
        assert_eq!(
            widest.map(|row| (row.left, row.top, row.right, row.bottom)),
            Some((10, 20, 110, 40))
        );
        assert!((rows.iter()).all(|row| {
            [(row.left, row.top), (row.left, row.bottom)]
                .iter()
                .all(|&(x, y)| {
                    let (dx, dy) = (30.0 - x as f32, (y as f32 - 30.0).abs() - 10.0);
                    dx <= 0.0 || dy <= 0.0 || dx.hypot(dy) <= 20.01
                })
        }));
    }

    #[test]
    fn a_box_cut_off_by_its_window_keeps_square_corners_there() {
        // The notch: its round top corners sit above the window, which clips the region.
        let rows = rows((0.0, -20.0), (100.0, 80.0), 20.0);
        let top = rows.iter().find(|row| row.top <= 0 && row.bottom > 0);
        assert_eq!(top.map(|row| (row.left, row.right)), Some((0, 100)));
        assert!(rows.iter().all(|row| row.bottom <= 60));
    }

    #[test]
    fn a_box_of_no_height_has_no_rows() {
        assert!(rows((0.0, 0.0), (100.0, 0.0), 20.0).is_empty());
        assert!(rows((0.2, 0.2), (0.5, 0.5), 0.0).is_empty());
    }

    #[test]
    fn frosted_is_blurrier_and_denser_and_clear_changes_nothing() {
        assert!(Material::Frosted.blur() > Material::Clear.blur());
        assert_eq!(Material::Clear.tint(0x00000070), 0x00000070);
        let frosted = Material::Frosted.tint(0x12345670);
        assert_eq!(frosted & 0xffffff00, 0x12345600, "only the alpha changes");
        assert!(frosted & 0xff > 0x70);
        assert_eq!(Material::Frosted.tint(0x000000ff), 0x000000ff);
        assert_eq!(Material::Frosted.tint(0x00000000) & 0xff, 89);
    }

    #[test]
    fn changes_are_drawn_and_still_frames_are_not() {
        let mut pace = Pace::default();
        assert!(pace.frame(true).draw);
        let step = pace.frame(false);
        assert!(!step.draw && !step.repace);
    }

    #[test]
    fn slows_once_still_and_speeds_up_on_the_next_change() {
        let mut pace = Pace::default();
        let mut repaced = 0;
        for _ in 0..SETTLE {
            repaced += u32::from(pace.frame(false).repace);
        }
        assert_eq!(repaced, 1);
        assert!(pace.is_still());
        let step = pace.frame(true);
        assert_eq!(
            step,
            Step {
                draw: true,
                repace: true
            }
        );
        assert!(!pace.is_still());
        assert!(!pace.frame(true).repace, "already at full rate");
    }

    #[test]
    fn still_glass_still_refreshes_now_and_then() {
        let mut pace = Pace::default();
        let drawn = (0..SETTLE + 4 * REFRESH)
            .filter(|_| pace.frame(false).draw)
            .count();
        assert_eq!(drawn, 4);
    }
}
