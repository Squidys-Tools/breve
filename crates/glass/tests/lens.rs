//! The lens shader, checked on a GPU (software Vulkan is enough) and, for the screen read, on an
//! X server. Without either they are skipped, unless `BREVE_LIVE_TESTS` is set (CI, and
//! `scripts/check-glass-linux.sh`), where a missing GPU or display is a failure.
#![cfg(target_os = "linux")]
#![expect(clippy::unwrap_used, reason = "tests")]

use glass::{Gpu, Image, Outline, Placed};
use model::glass::Material;

fn live_required() -> bool {
    std::env::var_os("BREVE_LIVE_TESTS").is_some()
}

fn gpu() -> Option<Gpu> {
    match Gpu::new() {
        Ok(gpu) => Some(gpu),
        Err(why) if live_required() => panic!("no GPU: {why}"),
        Err(why) => {
            eprintln!("skipped, no GPU: {why}");
            None
        }
    }
}

fn solid(width: u32, height: u32, bgr: [u8; 3]) -> Image {
    filled(width, height, |_, _| bgr)
}

fn filled(width: u32, height: u32, color: impl Fn(u32, u32) -> [u8; 3]) -> Image {
    let mut bgra = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let [b, g, r] = color(x, y);
            bgra.extend_from_slice(&[b, g, r, 255]);
        }
    }
    Image {
        width,
        height,
        bgra,
    }
}

fn pixel(image: &Image, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * image.width + x) * 4) as usize;
    image.bgra[at..at + 4].try_into().unwrap()
}

/// A 400x160 window 100 px in from the reading's left, the notch's body 210 px tall so its top
/// corners are cut off above the window, as on the island.
fn placed() -> Placed {
    Placed {
        origin: (100, 20),
        size: (400, 160),
        scale: 1.0,
        outline: Outline {
            x: 0.0,
            y: -50.0,
            width: 400.0,
            height: 210.0,
            radius: 30.0,
        },
        blur: Material::Clear.lens_blur(),
    }
}

#[test]
fn the_shaders_are_valid_wgsl() {
    for (name, source) in [
        ("lens.wgsl", include_str!("../src/lens.wgsl")),
        ("mips.wgsl", include_str!("../src/mips.wgsl")),
    ] {
        let module = naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|why| panic!("{name}: {}", why.emit_to_string(source)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap_or_else(|why| panic!("{name}: {why:?}"));
    }
}

#[test]
fn a_flat_backdrop_shows_through_whole_inside_and_not_at_all_outside() {
    let Some(gpu) = gpu() else { return };
    let source = gpu.source(&solid(600, 300, [90, 90, 90])).unwrap();
    let lens = gpu.render(&source, placed()).unwrap();
    assert_eq!((lens.width, lens.height), (400, 160));
    // The face, well in from every edge: the backdrop's own grey, dimmed for the text on it.
    for channel in &pixel(&lens, 200, 80)[..3] {
        assert!(
            (i32::from(*channel) - 60).abs() <= 2,
            "{:?}",
            pixel(&lens, 200, 80)
        );
    }
    assert_eq!(pixel(&lens, 200, 80)[3], 255);
    // The bottom-left corner is rounded away: nothing there for the desktop to show through.
    assert_eq!(pixel(&lens, 0, 159), [0, 0, 0, 0]);
    // A hairline of light runs along the very edge.
    assert!(pixel(&lens, 200, 159)[1] > 150);
}

#[test]
fn white_behind_is_dimmed_enough_for_white_text() {
    let Some(gpu) = gpu() else { return };
    let source = gpu.source(&solid(600, 300, [255; 3])).unwrap();
    let lens = gpu.render(&source, placed()).unwrap();
    // Before the notch's own fill, which darkens it further.
    let face = pixel(&lens, 200, 80)[1];
    assert!((100..130).contains(&face), "{face}");
}

#[test]
fn the_edge_shows_what_is_further_in() {
    let Some(gpu) = gpu() else { return };
    let at_edge = |white: std::ops::Range<u32>| {
        let behind = filled(
            600,
            300,
            |x, _| {
                if white.contains(&x) { [255; 3] } else { [0; 3] }
            },
        );
        let lens = gpu.render(&gpu.source(&behind).unwrap(), placed()).unwrap();
        pixel(&lens, 3, 80)[1]
    };
    // The window starts 100 px in. What is beside it stays out; what is well inside shows.
    let (nothing, beside, inside) = (at_edge(0..0), at_edge(0..100), at_edge(115..180));
    assert!(beside <= nothing + 10, "beside {beside}, none {nothing}");
    assert!(inside > nothing + 60, "inside {inside}, none {nothing}");
}

#[test]
fn stripes_behind_are_blurred_and_saturated_colour_survives() {
    let Some(gpu) = gpu() else { return };
    let stripes = filled(
        600,
        300,
        |x, _| if (x / 6) % 2 == 0 { [0; 3] } else { [255; 3] },
    );
    let source = gpu.source(&stripes).unwrap();
    let contrast = |material: Material| {
        let placed = Placed {
            blur: material.lens_blur(),
            ..placed()
        };
        let lens = gpu.render(&source, placed).unwrap();
        let row: Vec<u8> = (150..250).map(|x| pixel(&lens, x, 80)[1]).collect();
        f32::from(row.iter().max().copied().unwrap() - row.iter().min().copied().unwrap()) / 255.0
    };
    let clear = contrast(Material::Clear);
    assert!(clear < 0.4, "contrast {clear}");
    // Frosted keeps well under half of that.
    let frosted = contrast(Material::Frosted);
    assert!(frosted < clear / 2.0, "frosted {frosted}, clear {clear}");

    let red = gpu
        .render(
            &gpu.source(&solid(600, 300, [0, 0, 200])).unwrap(),
            placed(),
        )
        .unwrap();
    let [b, _, r, _] = pixel(&red, 200, 80);
    assert!(r >= 200 && b == 0, "{:?}", pixel(&red, 200, 80));
}
