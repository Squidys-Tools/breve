//! The colours a picture is mostly made of, for glass that takes after it.

/// Hues are counted in this many equal parts.
const HUES: usize = 24;
/// How much of a picture's colour a second one needs to be shown beside the first.
const SECOND: f32 = 0.12;
/// How colourful a picture has to be, on average, to give any.
const LEAST: f32 = 0.04;

/// A picture's main colour and the next one unlike it, or the main one twice; red, green, blue, 0 to
/// 1, as vivid whatever the picture. None from a grey one. `pixels` are red, green, blue, alpha.
pub fn colours(pixels: impl IntoIterator<Item = [u8; 4]>) -> Option<[[f32; 3]; 2]> {
    let mut sums = [[0.0f32; 4]; HUES];
    let mut count = 0.0;
    for [red, green, blue, alpha] in pixels {
        let [red, green, blue, alpha] =
            [red, green, blue, alpha].map(|part| f32::from(part) / 255.0);
        count += 1.0;
        let most = red.max(green).max(blue);
        let chroma = most - red.min(green).min(blue);
        if chroma <= 0.0 {
            continue;
        }
        let weight = chroma * alpha;
        let hue = hue([red, green, blue], most, chroma);
        let sum = &mut sums[(hue * HUES as f32) as usize % HUES];
        for (total, part) in sum.iter_mut().zip([red, green, blue, 1.0]) {
            *total += part * weight;
        }
    }
    let whole: f32 = sums.iter().map(|sum| sum[3]).sum();
    if whole < LEAST * count || whole <= 0.0 {
        return None;
    }
    let most = |apart: Option<usize>| {
        (0..HUES)
            .filter(|at| {
                apart.is_none_or(|from| {
                    let off = at.abs_diff(from);
                    off.min(HUES - off) > 2
                })
            })
            .max_by(|one, other| sums[*one][3].total_cmp(&sums[*other][3]))
    };
    let first = most(None)?;
    let second = most(Some(first)).filter(|at| sums[*at][3] > SECOND * whole);
    Some([first, second.unwrap_or(first)].map(|at| vivid(sums[at])))
}

/// Where a colour is round the wheel, 0 to 1.
fn hue([red, green, blue]: [f32; 3], most: f32, chroma: f32) -> f32 {
    let sixth = if most == red {
        (green - blue) / chroma
    } else if most == green {
        (blue - red) / chroma + 2.0
    } else {
        (red - green) / chroma + 4.0
    };
    (sixth / 6.0).rem_euclid(1.0)
}

/// The colour a sum is of, at full brightness and no paler than half.
fn vivid([red, green, blue, _]: [f32; 4]) -> [f32; 3] {
    let most = red.max(green).max(blue).max(f32::MIN_POSITIVE);
    let least = red.min(green).min(blue) / most;
    let pale = if least > 0.5 {
        0.5 / (1.0 - least)
    } else {
        1.0
    };
    [red, green, blue].map(|part| 1.0 - (1.0 - part / most) * pale)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(parts: &[([u8; 4], usize)]) -> Vec<[u8; 4]> {
        (parts.iter())
            .flat_map(|&(pixel, count)| std::iter::repeat_n(pixel, count))
            .collect()
    }

    #[test]
    fn a_picture_gives_its_two_main_colours() {
        let sunset = picture(&[
            ([200, 60, 20, 255], 60),
            ([30, 40, 160, 255], 40),
            ([255, 255, 255, 255], 100),
        ]);
        let Some([first, second]) = colours(sunset) else {
            panic!("no colours");
        };
        assert!(first[0] == 1.0 && first[2] < 0.3, "{first:?}");
        assert!(second[2] == 1.0 && second[0] < 0.3, "{second:?}");
    }

    #[test]
    fn a_speck_is_not_a_second_colour() {
        let green = picture(&[([40, 180, 60, 255], 95), ([220, 30, 30, 255], 5)]);
        let Some([first, second]) = colours(green) else {
            panic!("no colours");
        };
        assert_eq!(first, second);
    }

    #[test]
    fn a_grey_picture_or_none_gives_none() {
        assert_eq!(colours(picture(&[([120, 120, 122, 255], 50)])), None);
        assert_eq!(colours(picture(&[([255, 0, 0, 0], 50)])), None);
        assert_eq!(colours([]), None);
    }
}
