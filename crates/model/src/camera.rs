//! The Camera kit's rules: which of a camera's sizes to ask for, and its frames turned into the
//! top-down BGRA GPUI draws, mirrored, as a looking glass shows you.

/// Narrower than this looks soft across the open notch at 200%; wider is more than it needs.
const WANT: u32 = 960;

/// A frame as the kit draws it: top-down BGRA, opaque, already mirrored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// What the camera's thread tells the kit.
#[derive(Debug)]
pub enum Event {
    Frame(Frame),
    Failed(Failure),
}

/// Why there is no picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    NoCamera,
    /// The system's privacy setting, or the device's permissions, keep breve out.
    Denied,
    /// Another app holds it.
    Busy,
    /// It opened and then stopped, or never gave a frame breve can read.
    Broken,
}

/// One way a camera can send: its frame size and rate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub fps: f32,
}

/// Below this a face moves in steps; webcams offer it for their larger uncompressed sizes.
const SMOOTH: f32 = 20.0;

/// Of a camera's modes, the one to ask for: the smallest at least [`WANT`] wide, or the
/// largest when none is, leaving out slow ones while a smooth one is offered. Of the same size,
/// the fastest.
pub fn pick(modes: &[Mode]) -> Option<usize> {
    let smooth = modes.iter().any(|mode| mode.fps >= SMOOTH);
    let offered = (0..modes.len()).filter(|at| !smooth || modes[*at].fps >= SMOOTH);
    let area = |at: &usize| u64::from(modes[*at].width) * u64::from(modes[*at].height);
    let faster = |a: &usize, b: &usize| modes[*a].fps.total_cmp(&modes[*b].fps);
    let wide: Vec<usize> = offered
        .clone()
        .filter(|at| modes[*at].width >= WANT)
        .collect();
    match wide.is_empty() {
        false => wide
            .into_iter()
            .min_by(|a, b| area(a).cmp(&area(b)).then(faster(b, a))),
        true => offered.max_by(|a, b| area(a).cmp(&area(b)).then(faster(a, b))),
    }
}

/// A frame of BGRX rows `stride` bytes apart (Windows' RGB32), the last row first if
/// `bottom_up`. None if `source` is too short for its size.
pub fn bgrx(
    source: &[u8],
    width: u32,
    height: u32,
    stride: usize,
    bottom_up: bool,
) -> Option<Frame> {
    mirrored(
        source,
        width,
        height,
        stride,
        4,
        |input, output| {
            output[..3].copy_from_slice(&input[..3]);
        },
        bottom_up,
    )
}

/// A frame of packed RGB rows, as a JPEG decodes.
pub fn rgb(source: &[u8], width: u32, height: u32) -> Option<Frame> {
    let stride = width as usize * 3;
    mirrored(
        source,
        width,
        height,
        stride,
        3,
        |input, output| {
            output[0] = input[2];
            output[1] = input[1];
            output[2] = input[0];
        },
        false,
    )
}

/// A frame of YUYV (YUY2) rows `stride` bytes apart: two pixels share four bytes, Y0 U Y1 V.
pub fn yuyv(source: &[u8], width: u32, height: u32, stride: usize) -> Option<Frame> {
    let (w, h) = (width as usize, height as usize);
    if w % 2 != 0 || source.len() < stride * h.saturating_sub(1) + w * 2 {
        return None;
    }
    let mut pixels = vec![0xff; w * h * 4];
    for (y, out_row) in pixels.chunks_exact_mut(w * 4).enumerate() {
        let row = &source[y * stride..y * stride + w * 2];
        for (pair, quad) in row.as_chunks::<4>().0.iter().enumerate() {
            let (u, v) = (quad[1], quad[3]);
            for (half, luma) in [quad[0], quad[2]].into_iter().enumerate() {
                let x = w - 1 - (pair * 2 + half);
                let [r, g, b] = to_rgb(luma, u, v);
                out_row[x * 4..x * 4 + 3].copy_from_slice(&[b, g, r]);
            }
        }
    }
    Some(Frame {
        width,
        height,
        pixels,
    })
}

/// BT.601 limited range, as webcams send.
fn to_rgb(y: u8, u: u8, v: u8) -> [u8; 3] {
    let c = (i32::from(y) - 16) * 298;
    let d = i32::from(u) - 128;
    let e = i32::from(v) - 128;
    let clamp = |value: i32| ((value + 128) >> 8).clamp(0, 255) as u8;
    [
        clamp(c + 409 * e),
        clamp(c - 100 * d - 208 * e),
        clamp(c + 516 * d),
    ]
}

/// Rows of `bytes`-byte pixels, `stride` apart, each turned to BGR by `pixel` and laid down
/// right to left.
fn mirrored(
    source: &[u8],
    width: u32,
    height: u32,
    stride: usize,
    bytes: usize,
    pixel: impl Fn(&[u8], &mut [u8]),
    bottom_up: bool,
) -> Option<Frame> {
    let (w, h) = (width as usize, height as usize);
    if stride < w * bytes || source.len() < stride * h.saturating_sub(1) + w * bytes {
        return None;
    }
    let mut pixels = vec![0xff; w * h * 4];
    for (y, out_row) in pixels.chunks_exact_mut(w * 4).enumerate() {
        let from = if bottom_up { h - 1 - y } else { y };
        let row = &source[from * stride..from * stride + w * bytes];
        for (x, input) in row.chunks_exact(bytes).enumerate() {
            let at = (w - 1 - x) * 4;
            pixel(input, &mut out_row[at..at + 4]);
        }
    }
    Some(Frame {
        width,
        height,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_smallest_smooth_mode_wide_enough_or_else_the_largest() {
        let mode = |width, height, fps| Mode { width, height, fps };
        let modes = [
            mode(640, 480, 30.0),
            mode(1920, 1080, 30.0),
            mode(1280, 720, 10.0),
            mode(1280, 720, 30.0),
            mode(320, 240, 30.0),
        ];
        assert_eq!(
            pick(&modes),
            Some(3),
            "720p, at the rate that moves smoothly"
        );
        assert_eq!(
            pick(&[mode(1280, 720, 10.0), mode(640, 480, 30.0)]),
            Some(1),
            "a slow large size loses to a smooth small one"
        );
        assert_eq!(pick(&[mode(640, 480, 30.0), mode(800, 600, 30.0)]), Some(1));
        assert_eq!(
            pick(&[mode(1280, 720, 5.0)]),
            Some(0),
            "slow is better than none"
        );
        assert_eq!(pick(&[]), None);
    }

    #[test]
    fn rgb32_is_mirrored_opaque_and_set_upright() {
        // Two rows of two pixels, a padding byte pair after each, the bottom row first.
        let source = [
            1, 2, 3, 0, 4, 5, 6, 0, 9, 9, //
            7, 8, 9, 0, 10, 11, 12, 0, 9, 9,
        ];
        let frame = bgrx(&source, 2, 2, 10, true).unwrap();
        assert_eq!(
            frame.pixels,
            [10, 11, 12, 255, 7, 8, 9, 255, 4, 5, 6, 255, 1, 2, 3, 255]
        );
        let upright = bgrx(&source, 2, 2, 10, false).unwrap();
        assert_eq!(&upright.pixels[..8], &[4, 5, 6, 255, 1, 2, 3, 255]);
    }

    #[test]
    fn rgb_turns_to_bgra_mirrored() {
        let frame = rgb(&[1, 2, 3, 4, 5, 6], 2, 1).unwrap();
        assert_eq!(frame.pixels, [6, 5, 4, 255, 3, 2, 1, 255]);
    }

    #[test]
    fn yuyv_turns_grey_and_white_and_mirrors() {
        // Y 16 is black and 235 white in limited range; U and V at 128 carry no colour.
        let frame = yuyv(&[16, 128, 235, 128], 2, 1, 4).unwrap();
        assert_eq!(frame.pixels, [255, 255, 255, 255, 0, 0, 0, 255]);
    }

    #[test]
    fn a_short_buffer_is_no_frame() {
        assert_eq!(bgrx(&[0; 7], 2, 1, 8, false), None);
        assert_eq!(rgb(&[0; 5], 2, 1), None);
        assert_eq!(yuyv(&[0; 3], 2, 1, 4), None);
        assert_eq!(yuyv(&[0; 8], 3, 1, 8), None, "YUYV pairs pixels");
    }
}
