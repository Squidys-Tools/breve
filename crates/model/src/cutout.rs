//! What the Cutout kit does with a subject once it is cut out: the box it fills, and how it is
//! put on what goes behind it. Pictures are straight (not premultiplied) RGBA, row by row.

use rayon::prelude::*;

use crate::matte::box_mean;

/// What a cut-out subject is put on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backdrop {
    /// Nothing: the PNG keeps its transparency.
    #[default]
    Clear,
    White,
    Black,
    /// The picture's own background, blurred as a camera's portrait mode would, with the
    /// subject's colours kept out of it so no halo shows around the subject.
    Blur,
}

impl Backdrop {
    pub const ALL: [Backdrop; 4] = [
        Backdrop::Clear,
        Backdrop::White,
        Backdrop::Black,
        Backdrop::Blur,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Backdrop::Clear => "Transparent",
            Backdrop::White => "White",
            Backdrop::Black => "Black",
            Backdrop::Blur => "Blur",
        }
    }

    fn colour(self) -> Option<[u8; 3]> {
        match self {
            Backdrop::White => Some([255, 255, 255]),
            Backdrop::Black => Some([0, 0, 0]),
            Backdrop::Clear | Backdrop::Blur => None,
        }
    }
}

/// A box in pixels: left, top, width and height.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

/// Alpha at or below this is taken for empty when finding the subject's box: a faint haze
/// left at a far corner shouldn't keep the whole picture.
const FAINT: u8 = 12;

/// The box around the subject in an RGBA picture of `w × h`, padded by `margin` of its
/// longer side and kept inside the picture; `None` if nothing is left.
pub fn subject_box(rgba: &[u8], w: usize, h: usize, margin: f32) -> Option<Rect> {
    let solid = |i: usize| rgba[i * 4 + 3] > FAINT;
    let rows: Vec<usize> = (0..h)
        .into_par_iter()
        .filter(|&y| (0..w).any(|x| solid(y * w + x)))
        .collect();
    let (&top, &bottom) = (rows.first()?, rows.last()?);
    let (left, right) = (0..w)
        .into_par_iter()
        .filter(|&x| (top..=bottom).any(|y| solid(y * w + x)))
        .fold(|| (usize::MAX, 0), |(lo, hi), x| (lo.min(x), hi.max(x)))
        .reduce(|| (usize::MAX, 0), |a, b| (a.0.min(b.0), a.1.max(b.1)));
    let pad = ((right - left + 1).max(bottom - top + 1) as f32 * margin).round() as usize;
    let (x0, y0) = (left.saturating_sub(pad), top.saturating_sub(pad));
    let (x1, y1) = ((right + pad).min(w - 1), (bottom + pad).min(h - 1));
    Some(Rect {
        x: x0,
        y: y0,
        w: x1 - x0 + 1,
        h: y1 - y0 + 1,
    })
}

/// The part of an RGBA picture of width `w` inside `rect`.
pub fn crop(rgba: &[u8], w: usize, rect: Rect) -> Vec<u8> {
    let mut out = Vec::with_capacity(rect.w * rect.h * 4);
    for y in rect.y..rect.y + rect.h {
        out.extend_from_slice(&rgba[(y * w + rect.x) * 4..(y * w + rect.x + rect.w) * 4]);
    }
    out
}

/// The cut-out `cut` put on `backdrop`; `original` is the picture it was cut from, the same
/// size, which the blur is made of. Opaque unless the backdrop is clear.
pub fn compose(cut: &[u8], original: &[u8], w: usize, h: usize, backdrop: Backdrop) -> Vec<u8> {
    match backdrop {
        Backdrop::Clear => cut.to_vec(),
        Backdrop::White | Backdrop::Black => {
            let colour = backdrop.colour().unwrap_or_default();
            over(cut, |_, c| colour[c] as f32)
        }
        Backdrop::Blur => {
            let behind = blurred_background(cut, original, w, h);
            over(cut, |i, c| behind[c][i])
        }
    }
}

/// `cut` over a backdrop whose channel `c` at pixel `i` is `behind(i, c)`, 0..255.
fn over(cut: &[u8], behind: impl Fn(usize, usize) -> f32 + Sync) -> Vec<u8> {
    let mut out = vec![0; cut.len()];
    out.par_chunks_mut(4)
        .zip(cut.par_chunks(4))
        .enumerate()
        .for_each(|(i, (dst, src))| {
            let a = src[3] as f32 / 255.0;
            for c in 0..3 {
                let v = src[c] as f32 * a + behind(i, c) * (1.0 - a);
                dst[c] = v.round().clamp(0.0, 255.0) as u8;
            }
            dst[3] = 255;
        });
    out
}

/// The original's background blurred by three box passes (close to a Gaussian) of a 120th of
/// its longer side, each pixel averaging only what lies behind the subject in proportion to how
/// clear it is (a normalised convolution), so the subject's own colours don't bleed into it.
fn blurred_background(cut: &[u8], original: &[u8], w: usize, h: usize) -> [Vec<f32>; 3] {
    let r = (w.max(h) / 120).max(1);
    let clear: Vec<f32> = cut
        .iter()
        .skip(3)
        .step_by(4)
        .map(|a| 1.0 - *a as f32 / 255.0)
        .collect();
    let blur3 = |plane: Vec<f32>| {
        let once = box_mean(&plane, w, h, r);
        let twice = box_mean(&once, w, h, r);
        box_mean(&twice, w, h, r)
    };
    let weight = blur3(clear.clone());
    let mut planes: [Vec<f32>; 3] = Default::default();
    for (c, plane) in planes.iter_mut().enumerate() {
        let weighted: Vec<f32> = (0..w * h)
            .map(|i| original[i * 4 + c] as f32 * clear[i])
            .collect();
        let sum = blur3(weighted);
        *plane = sum
            .par_iter()
            .zip(&weight)
            .enumerate()
            .map(|(i, (s, wt))| {
                if *wt > 1e-3 {
                    s / wt
                } else {
                    original[i * 4 + c] as f32
                }
            })
            .collect();
    }
    planes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `w × h` picture, clear but for an opaque `rect` of `colour`.
    fn picture(w: usize, h: usize, rect: Rect, colour: [u8; 3]) -> Vec<u8> {
        let mut rgba = vec![0; w * h * 4];
        for y in rect.y..rect.y + rect.h {
            for x in rect.x..rect.x + rect.w {
                let i = (y * w + x) * 4;
                rgba[i..i + 3].copy_from_slice(&colour);
                rgba[i + 3] = 255;
            }
        }
        rgba
    }

    #[test]
    fn the_box_hugs_the_subject_with_its_margin_inside_the_picture() {
        let subject = Rect {
            x: 20,
            y: 30,
            w: 40,
            h: 20,
        };
        let rgba = picture(100, 80, subject, [200, 10, 10]);
        assert_eq!(subject_box(&rgba, 100, 80, 0.0), Some(subject));
        // A tenth of the longer side (40) is 4 on every side.
        assert_eq!(
            subject_box(&rgba, 100, 80, 0.1),
            Some(Rect {
                x: 16,
                y: 26,
                w: 48,
                h: 28
            })
        );
        // At the corner, the margin stops at the edges.
        let corner = picture(
            50,
            50,
            Rect {
                x: 0,
                y: 0,
                w: 10,
                h: 10,
            },
            [1, 2, 3],
        );
        assert_eq!(
            subject_box(&corner, 50, 50, 0.5),
            Some(Rect {
                x: 0,
                y: 0,
                w: 15,
                h: 15
            })
        );
    }

    #[test]
    fn a_faint_haze_is_not_the_subject_and_an_empty_cut_has_no_box() {
        let mut rgba = picture(
            30,
            30,
            Rect {
                x: 10,
                y: 10,
                w: 5,
                h: 5,
            },
            [9, 9, 9],
        );
        rgba[3] = FAINT;
        assert_eq!(
            subject_box(&rgba, 30, 30, 0.0),
            Some(Rect {
                x: 10,
                y: 10,
                w: 5,
                h: 5
            })
        );
        assert_eq!(subject_box(&vec![0; 30 * 30 * 4], 30, 30, 0.1), None);
    }

    #[test]
    fn crop_takes_the_rows_of_the_box() {
        let rgba: Vec<u8> = (0..4 * 3 * 4).map(|v| v as u8).collect();
        let part = crop(
            &rgba,
            4,
            Rect {
                x: 1,
                y: 1,
                w: 2,
                h: 2,
            },
        );
        assert_eq!(&part[..4], &rgba[(4 + 1) * 4..(4 + 2) * 4]);
        assert_eq!(&part[8..12], &rgba[(2 * 4 + 1) * 4..(2 * 4 + 2) * 4]);
        assert_eq!(part.len(), 16);
    }

    #[test]
    fn a_colour_backdrop_shows_through_in_proportion_to_alpha() {
        let cut = vec![200, 100, 0, 255, 200, 100, 0, 0, 200, 100, 0, 128];
        let white = compose(&cut, &cut, 3, 1, Backdrop::White);
        assert_eq!(&white[..4], &[200, 100, 0, 255]);
        assert_eq!(&white[4..8], &[255, 255, 255, 255]);
        assert_eq!(&white[8..12], &[227, 177, 127, 255]);
        assert_eq!(compose(&cut, &cut, 3, 1, Backdrop::Clear), cut);
    }

    #[test]
    fn the_blur_keeps_the_subjects_colour_out_of_the_background() {
        let (w, h) = (60, 20);
        let subject = Rect {
            x: 20,
            y: 0,
            w: 20,
            h: 20,
        };
        let cut = picture(w, h, subject, [255, 0, 0]);
        // The original: the red subject on a flat blue background.
        let mut original = picture(w, h, Rect { x: 0, y: 0, w, h }, [0, 0, 255]);
        original
            .chunks_mut(4)
            .zip(cut.chunks(4))
            .filter(|(_, c)| c[3] == 255)
            .for_each(|(o, _)| o[..3].copy_from_slice(&[255, 0, 0]));
        let out = compose(&cut, &original, w, h, Backdrop::Blur);
        // Right beside the subject, the background is still pure blue: no red halo.
        let beside = &out[(10 * w + 19) * 4..][..4];
        assert_eq!(beside, &[0, 0, 255, 255]);
        let inside = &out[(10 * w + 30) * 4..][..4];
        assert_eq!(inside, &[255, 0, 0, 255]);
    }
}
