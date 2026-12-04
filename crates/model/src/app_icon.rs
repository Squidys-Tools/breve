//! The app's icon: a b wearing its breve (b̆) on a rounded satin tile, with the breve in blue. A
//! release carries it dark and light; any other build carries only a blue anodised one, so a
//! development build is told apart at a glance. Drawn in code so there is no binary asset;
//! `build.rs` renders each at every size into the exe's icon resources.

type Rgb = [f32; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Dark,
    Light,
    Dev,
}

/// The icon groups a build carries, by resource id: `icon_choice` picks among the same ids.
pub fn resources(release: bool) -> Vec<(u16, Style)> {
    match release {
        true => vec![(1, Style::Dark), (2, Style::Light)],
        false => vec![(1, Style::Dev)],
    }
}

/// Samples per pixel along each axis.
const SUPERSAMPLE: usize = 4;

/// The shape is laid out on a 256-unit grid; the tile spans 16..240 with corners of 56.
const TILE: (f32, f32, f32) = (16.0, 240.0, 56.0);
const RIM: f32 = 3.0;

const BLUE: (Rgb, Rgb) = ([76.0, 157.0, 255.0], [47.0, 107.0, 255.0]);
const WHITE: Rgb = [255.0, 255.0, 255.0];

/// How far inside the tile's edge a point is: negative outside.
fn depth_in_tile(x: f32, y: f32) -> f32 {
    let (low, high, radius) = TILE;
    let centre = (low + high) / 2.0;
    let flat = (high - low) / 2.0 - radius;
    let (dx, dy) = ((x - centre).abs() - flat, (y - centre).abs() - flat);
    let outside = dx.max(0.0).hypot(dy.max(0.0));
    radius - outside - dx.max(dy).min(0.0)
}

fn in_disc(x: f32, y: f32, (cx, cy): (f32, f32), radius: f32) -> bool {
    (x - cx).hypot(y - cy) <= radius
}

/// The b: a round-ended stem and a ring for its bowl.
fn in_b(x: f32, y: f32) -> bool {
    let stem = (66.0..=98.0).contains(&x)
        && (in_disc(x, y, (82.0, 66.0), 16.0)
            || in_disc(x, y, (82.0, 192.0), 16.0)
            || (66.0..=192.0).contains(&y));
    let bowl = in_disc(x, y, (136.4, 150.0), 54.0) && !in_disc(x, y, (142.0, 150.0), 30.0);
    stem || bowl
}

/// The breve above the bowl: a crescent between two arcs that meet at round tips.
fn in_breve(x: f32, y: f32) -> bool {
    const LEFT: f32 = 118.0;
    const WIDTH: f32 = 72.0;
    const TOP: f32 = 56.0;
    const HALF: f32 = 5.0;
    if in_disc(x, y, (LEFT, TOP), HALF) || in_disc(x, y, (LEFT + WIDTH, TOP), HALF) {
        return true;
    }
    if !(LEFT..=LEFT + WIDTH).contains(&x) {
        return false;
    }
    let bend = {
        let t = (x - LEFT) / WIDTH;
        t * (1.0 - t)
    };
    (TOP + 44.0 * bend - HALF..=TOP + 108.0 * bend + HALF).contains(&y)
}

fn in_glyph(x: f32, y: f32) -> bool {
    in_b(x, y) || in_breve(x, y)
}

fn mix((from, to): (Rgb, Rgb), t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * t)
}

fn over(base: Rgb, top: Rgb, alpha: f32) -> Rgb {
    mix((base, top), alpha)
}

/// A gradient through three stops, the middle one at `middle`.
fn mix3(stops: [Rgb; 3], middle: f32, t: f32) -> Rgb {
    match t < middle {
        true => mix((stops[0], stops[1]), t / middle),
        false => mix((stops[1], stops[2]), (t - middle) / (1.0 - middle)),
    }
}

/// The dark tile's rim: lit along the top, faint down the sides, a little brighter at the foot.
fn rim_light(down: f32) -> f32 {
    match down < 0.4 {
        true => 0.38 - 0.3 * down / 0.4,
        false => 0.08 + 0.06 * (down - 0.4) / 0.6,
    }
}

/// Fine horizontal streaks for brushed metal: one brightness per sliver of grid row.
fn brushed(x: f32, y: f32) -> f32 {
    let hash = |n: u32| {
        let n = n.wrapping_mul(0x9e37_79b1) ^ 0x85eb_ca6b;
        (n ^ (n >> 15)).wrapping_mul(0x2c1b_3c6d) >> 8
    };
    let row = hash((y * 2.0) as u32) as f32 / (1u32 << 24) as f32;
    let drift = hash((y * 2.0) as u32 ^ ((x / 48.0) as u32) << 20) as f32 / (1u32 << 24) as f32;
    (row * 0.7 + drift * 0.3 - 0.5) * 0.12
}

/// The colour at a point on the grid, or `None` outside the tile.
fn colour(style: Style, x: f32, y: f32) -> Option<Rgb> {
    let depth = depth_in_tile(x, y);
    if depth < 0.0 {
        return None;
    }
    let (low, high, _) = TILE;
    let down = (y - low) / (high - low);
    let glyph = in_glyph(x, y);
    Some(match style {
        Style::Dark | Style::Light => {
            let dark = style == Style::Dark;
            let tile = match dark {
                true => mix(([52.0, 55.0, 62.0], [22.0, 23.0, 27.0]), down),
                false => mix(([247.0, 248.0, 250.0], [217.0, 221.0, 227.0]), down),
            };
            let tile = match (depth < RIM, dark) {
                (false, _) => tile,
                (true, true) => over(tile, WHITE, rim_light(down)),
                (true, false) => match down < 0.5 {
                    true => over(tile, WHITE, 1.0 - down * 1.8),
                    false => over(tile, [91.0, 98.0, 108.0], (down - 0.5) * 1.2),
                },
            };
            match (in_breve(x, y), glyph, dark) {
                (true, _, _) => mix(BLUE, (x - 118.0) / 72.0),
                (false, true, true) => [241.0, 243.0, 246.0],
                (false, true, false) => {
                    mix(([42.0, 45.0, 51.0], [13.0, 14.0, 17.0]), (y - 50.0) / 158.0)
                }
                (false, false, _) => tile,
            }
        }
        Style::Dev => {
            let anodised = mix3(
                [
                    [77.0, 141.0, 255.0],
                    [36.0, 89.0, 224.0],
                    [23.0, 60.0, 158.0],
                ],
                0.55,
                down,
            );
            let grain = brushed(x, y);
            let tile = anodised.map(|c| (c * (1.0 + grain)).clamp(0.0, 255.0));
            let shine = 1.0 - ((x - 83.0).hypot(y - 43.0) / 157.0).min(1.0);
            let tile = over(tile, WHITE, shine * 0.5);
            let tile = match depth < RIM {
                true => over(tile, WHITE, (0.7 - down).max(0.0) * 0.8),
                false => tile,
            };
            match glyph {
                // Cut through to bare metal: shadowed under its top lip.
                true => {
                    let bare = mix(([201.0, 211.0, 230.0], WHITE), (y - 50.0) / 158.0);
                    match (in_glyph(x, y - 3.0), in_glyph(x, y - 6.0)) {
                        (false, _) => over(bare, [45.0, 50.0, 56.0], 0.55),
                        (true, false) => over(bare, [45.0, 50.0, 56.0], 0.3),
                        (true, true) => bare,
                    }
                }
                // Lit along its bottom edge.
                false if in_glyph(x, y - 3.0) => over(tile, [159.0, 192.0, 255.0], 0.7),
                false => tile,
            }
        }
    })
}

/// `size`×`size` BGRA pixels, top-down, straight alpha.
pub fn app_icon(style: Style, size: usize) -> Vec<u8> {
    let step = 256.0 / (size * SUPERSAMPLE) as f32;
    let mut pixels = Vec::with_capacity(size * size * 4);
    for row in 0..size {
        for column in 0..size {
            let (mut sum, mut hits) = ([0.0f32; 3], 0usize);
            for sy in 0..SUPERSAMPLE {
                for sx in 0..SUPERSAMPLE {
                    let x = ((column * SUPERSAMPLE + sx) as f32 + 0.5) * step;
                    let y = ((row * SUPERSAMPLE + sy) as f32 + 0.5) * step;
                    if let Some(rgb) = colour(style, x, y) {
                        (0..3).for_each(|i| sum[i] += rgb[i]);
                        hits += 1;
                    }
                }
            }
            let [r, g, b] = sum.map(|c| (c / hits.max(1) as f32).round() as u8);
            let alpha = (hits * 255) as f32 / (SUPERSAMPLE * SUPERSAMPLE) as f32;
            pixels.extend_from_slice(&[b, g, r, alpha.round() as u8]);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icon_choice;

    /// (red, green, blue, alpha) at a fraction of the way across and down.
    fn at(pixels: &[u8], size: usize, fx: f32, fy: f32) -> [u8; 4] {
        let (x, y) = ((fx * size as f32) as usize, (fy * size as f32) as usize);
        let i = (y * size + x) * 4;
        [pixels[i + 2], pixels[i + 1], pixels[i], pixels[i + 3]]
    }

    fn brightness([r, g, b, _]: [u8; 4]) -> u32 {
        (r as u32 + g as u32 + b as u32) / 3
    }

    fn blue([r, _, b, a]: [u8; 4]) -> bool {
        a == 255 && b > 150 && b > r + 80
    }

    /// The stem, the breve, and plain tile, at every size.
    const STEM: (f32, f32) = (0.32, 0.31);
    const BREVE: (f32, f32) = (0.6, 0.29);
    const TILE_ONLY: (f32, f32) = (0.8, 0.8);

    #[test]
    fn each_style_is_a_b_and_a_breve_on_its_tile_at_every_size() {
        for size in [16, 20, 24, 32, 48, 256] {
            for style in [Style::Dark, Style::Light, Style::Dev] {
                let p = app_icon(style, size);
                let pixel = |(fx, fy): (f32, f32)| at(&p, size, fx, fy);
                assert_eq!(p.len(), size * size * 4);
                assert_eq!(
                    pixel((0.0, 0.0))[3],
                    0,
                    "{style:?} {size}: clear in the corner"
                );
                let (stem, breve, tile) = (pixel(STEM), pixel(BREVE), pixel(TILE_ONLY));
                assert_eq!(tile[3], 255, "{style:?} {size}: the tile is opaque");
                match style {
                    Style::Dark => {
                        assert!(brightness(tile) < 60, "{size}: dark tile");
                        assert!(brightness(stem) > 220, "{size}: white b");
                        assert!(blue(breve), "{size}: blue breve, {breve:?}");
                    }
                    Style::Light => {
                        assert!(brightness(tile) > 200, "{size}: light tile");
                        assert!(brightness(stem) < 60, "{size}: ink b");
                        assert!(blue(breve), "{size}: blue breve, {breve:?}");
                    }
                    Style::Dev => {
                        assert!(blue(tile), "{size}: blue tile, {tile:?}");
                        assert!(brightness(stem) > 180, "{size}: bare-metal b, {stem:?}");
                        assert!(brightness(breve) > 180, "{size}: bare-metal breve");
                    }
                }
            }
        }
    }

    #[test]
    fn a_release_carries_the_icons_the_choice_picks_from() {
        assert_eq!(
            resources(true),
            [
                (icon_choice::DARK, Style::Dark),
                (icon_choice::LIGHT, Style::Light)
            ]
        );
        assert_eq!(resources(false), [(icon_choice::DARK, Style::Dev)]);
    }
}
