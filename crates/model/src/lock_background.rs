//! What the lock screen has behind it: the choice, as it is saved, and the colours a photo
//! gives a gradient.

/// Where the picture behind the clock comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Background {
    /// The player's cover, blurred; a quiet gradient while nothing plays.
    Cover,
    /// A gradient whose colours are picked from a photo.
    Gradient(String),
    /// The photo itself.
    Photo(String),
    /// A short video, looped.
    Video(String),
}

impl Background {
    /// The saved spelling: `cover`, or `gradient:`, `photo:` or `video:` and a path.
    pub fn spec(&self) -> String {
        match self {
            Background::Cover => "cover".to_owned(),
            Background::Gradient(path) => format!("gradient:{path}"),
            Background::Photo(path) => format!("photo:{path}"),
            Background::Video(path) => format!("video:{path}"),
        }
    }

    /// What `spec` made, or `Cover` for anything it doesn't know.
    pub fn parse(spec: &str) -> Self {
        let Some((kind, path)) = spec.split_once(':') else {
            return Background::Cover;
        };
        if path.is_empty() {
            return Background::Cover;
        }
        match kind {
            "gradient" => Background::Gradient(path.to_owned()),
            "photo" => Background::Photo(path.to_owned()),
            "video" => Background::Video(path.to_owned()),
            _ => Background::Cover,
        }
    }

    /// How dark the veil over it is (0 to 255), so white text reads on whatever it is.
    pub fn veil(&self) -> u8 {
        match self {
            Background::Cover => 105,
            Background::Gradient(_) => 40,
            Background::Photo(_) | Background::Video(_) => 95,
        }
    }
}

/// Colours closer than this (in RGB steps) count as one when picking a palette.
const APART: i32 = 70;

/// The four colours that stand for a picture, vivid ones first: the most common colours, each
/// well apart from the others, with colourful ones counting for more than grey ones.
pub fn palette(pixels: impl Iterator<Item = [u8; 3]>) -> [[u8; 3]; 4] {
    // 4 bits a channel: close shades share a bucket.
    let mut buckets = vec![([0u64; 3], 0.0f64); 4096];
    for [r, g, b] in pixels {
        let index = usize::from(r >> 4) << 8 | usize::from(g >> 4) << 4 | usize::from(b >> 4);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let saturation = f64::from(max - min) / f64::from(max.max(1));
        let weight = 1.0 + 3.0 * saturation;
        let (sum, total) = &mut buckets[index];
        for (sum, value) in sum.iter_mut().zip([r, g, b]) {
            *sum += (f64::from(value) * weight) as u64;
        }
        *total += weight;
    }
    let mut ranked: Vec<([u8; 3], f64)> = buckets
        .into_iter()
        .filter(|(_, total)| *total > 0.0)
        .map(|(sum, total)| (sum.map(|sum| (sum as f64 / total).round() as u8), total))
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));

    let mut chosen: Vec<[u8; 3]> = Vec::with_capacity(4);
    // Colours that are too alike are skipped, then looser ones allowed, so a plain picture
    // still gives something.
    for apart in [APART, APART / 2] {
        for (colour, _) in &ranked {
            if chosen.len() == 4 {
                break;
            }
            if chosen.iter().all(|kept| distance(*kept, *colour) >= apart) {
                chosen.push(*colour);
            }
        }
    }
    if chosen.is_empty() {
        chosen.push([24, 26, 40]);
    }
    std::array::from_fn(|i| chosen[i % chosen.len()])
}

fn distance(a: [u8; 3], b: [u8; 3]) -> i32 {
    a.iter()
        .zip(b)
        .map(|(a, b)| (i32::from(*a) - i32::from(b)).abs())
        .max()
        .unwrap_or(0)
}

fn brightness([r, g, b]: [u8; 3]) -> u32 {
    u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b)
}

/// The palette set on a screen's corners, lightest at the top left and darkest at the bottom
/// right: top left, top right, bottom left, bottom right.
pub fn corners(palette: [[u8; 3]; 4]) -> [[u8; 3]; 4] {
    let mut sorted = palette;
    sorted.sort_by_key(|colour| std::cmp::Reverse(brightness(*colour)));
    let [lightest, light, dark, darkest] = sorted;
    [lightest, light, dark, darkest]
}

/// The colour at (`x`, `y`), each 0 to 1 across the screen, blending the four corners smoothly.
pub fn mesh(corners: [[u8; 3]; 4], x: f32, y: f32) -> [u8; 3] {
    let ease = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let (x, y) = (ease(x), ease(y));
    std::array::from_fn(|channel| {
        let at = |i: usize| f32::from(corners[i][channel]);
        let top = at(0) + (at(1) - at(0)) * x;
        let bottom = at(2) + (at(3) - at(2)) * x;
        (top + (bottom - top) * y).round() as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_survives_being_saved() {
        for background in [
            Background::Cover,
            Background::Gradient("/home/a b/sky.jpg".into()),
            Background::Photo("/p/c:d.png".into()),
            Background::Video("/v/loop.mp4".into()),
        ] {
            assert_eq!(Background::parse(&background.spec()), background);
        }
    }

    #[test]
    fn what_is_not_understood_is_the_cover() {
        for spec in ["", "photo", "photo:", "slideshow:/x", ":/x"] {
            assert_eq!(Background::parse(spec), Background::Cover, "{spec:?}");
        }
    }

    #[test]
    fn a_two_colour_picture_gives_both_colours() {
        let red = [220, 30, 30];
        let blue = [20, 40, 200];
        let pixels = std::iter::repeat_n(red, 600).chain(std::iter::repeat_n(blue, 400));
        let colours = palette(pixels);
        assert!(
            colours.iter().any(|c| distance(*c, red) < 20),
            "{colours:?}"
        );
        assert!(
            colours.iter().any(|c| distance(*c, blue) < 20),
            "{colours:?}"
        );
    }

    #[test]
    fn a_small_vivid_patch_beats_a_large_grey_one() {
        let grey = [120, 120, 120];
        let orange = [240, 130, 20];
        let pixels = std::iter::repeat_n(grey, 700)
            .chain(std::iter::repeat_n([60, 60, 62], 400))
            .chain(std::iter::repeat_n(orange, 300));
        let colours = palette(pixels);
        assert_eq!(colours[0], orange);
    }

    #[test]
    fn shades_of_one_colour_are_not_four_colours() {
        let pixels = (0..200u8)
            .map(|i| [40 + i / 10, 90, 160 + i / 20])
            .chain(std::iter::repeat_n([250, 240, 10], 50));
        let colours = palette(pixels);
        let mut distinct = colours.to_vec();
        distinct.dedup();
        distinct.sort();
        distinct.dedup();
        assert_eq!(distinct.len(), 2, "{colours:?}");
    }

    #[test]
    fn a_flat_or_empty_picture_still_gives_four_colours() {
        assert_eq!(palette(std::iter::repeat_n([9, 9, 9], 50)), [[9, 9, 9]; 4]);
        assert_eq!(palette(std::iter::empty()), [[24, 26, 40]; 4]);
    }

    #[test]
    fn the_corners_run_from_light_to_dark() {
        let [tl, tr, bl, br] = corners([[10, 10, 10], [250, 250, 250], [90, 90, 90], [160; 3]]);
        assert_eq!([tl, tr, bl, br], [[250; 3], [160; 3], [90; 3], [10; 3]]);
    }

    #[test]
    fn the_mesh_meets_each_corner_and_blends_between() {
        let c = [[0, 0, 0], [200, 100, 0], [0, 100, 200], [200, 200, 200]];
        assert_eq!(mesh(c, 0.0, 0.0), c[0]);
        assert_eq!(mesh(c, 1.0, 0.0), c[1]);
        assert_eq!(mesh(c, 0.0, 1.0), c[2]);
        assert_eq!(mesh(c, 1.0, 1.0), c[3]);
        assert_eq!(mesh(c, 0.5, 0.0), [100, 50, 0]);
    }
}
