//! The lens shader, checked on a GPU (software Vulkan is enough) and, for the screen read, on an
//! X server. Without either they are skipped, unless `BREVE_LIVE_TESTS` is set (CI, and
//! `scripts/check-glass-linux.sh`), where a missing GPU or display is a failure.
#![cfg(target_os = "linux")]
#![expect(clippy::unwrap_used, reason = "tests")]

use glass::{Gpu, Image, Outline, Placed};
use model::glass::{Material, Style};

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
        blur: Material::Clear.blur(),
        optics: Style::Breve.recipe().optics,
        capsule: None,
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
    // The face, well in from every edge: the backdrop unchanged (it is grey, so saturating it
    // does nothing).
    for channel in &pixel(&lens, 200, 80)[..3] {
        assert!(
            (i32::from(*channel) - 90).abs() <= 2,
            "{:?}",
            pixel(&lens, 200, 80)
        );
    }
    assert_eq!(pixel(&lens, 200, 80)[3], 255);
    // The bottom-left corner is rounded away: nothing there for the desktop to show through.
    assert_eq!(pixel(&lens, 0, 159), [0, 0, 0, 0]);
    // The rim is lit: brighter than the face at the bottom edge, where the light is from above left.
    assert!(pixel(&lens, 200, 157)[1] > 90);
}

#[test]
fn the_edge_bends_in_what_is_beside_the_window() {
    let Some(gpu) = gpu() else { return };
    // White left of the window, black under it.
    let beside = filled(600, 300, |x, _| if x < 100 { [255; 3] } else { [0; 3] });
    let bent = gpu.render(&gpu.source(&beside).unwrap(), placed()).unwrap();
    let dark = gpu
        .render(&gpu.source(&solid(600, 300, [0; 3])).unwrap(), placed())
        .unwrap();
    // At the left edge the bevel pulls the white in; far from it nothing changes.
    let at_edge = (pixel(&bent, 3, 80)[1], pixel(&dark, 3, 80)[1]);
    assert!(at_edge.0 > at_edge.1 + 100, "{at_edge:?}");
    assert_eq!(pixel(&bent, 200, 80), pixel(&dark, 200, 80));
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
            blur: material.blur(),
            ..placed()
        };
        let lens = gpu.render(&source, placed).unwrap();
        let row: Vec<u8> = (150..250).map(|x| pixel(&lens, x, 80)[1]).collect();
        f32::from(row.iter().max().copied().unwrap() - row.iter().min().copied().unwrap()) / 255.0
    };
    // The Windows lens keeps 0.21 of 6 px stripes; the same blur here.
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

#[test]
fn the_capsule_is_glass_of_its_own_under_the_notch() {
    let Some(gpu) = gpu() else { return };
    let source = gpu.source(&solid(600, 300, [90, 90, 90])).unwrap();
    // A 160 px tall window: the notch's body ends at 110, a 120x32 capsule hangs at 120..152.
    let notch = Outline {
        height: 160.0,
        ..placed().outline
    };
    let capsule = Outline {
        x: 140.0,
        y: 120.0,
        width: 120.0,
        height: 32.0,
        radius: 16.0,
    };
    let lens = gpu
        .render(
            &source,
            Placed {
                outline: notch,
                capsule: Some(capsule),
                ..placed()
            },
        )
        .unwrap();
    assert_eq!(pixel(&lens, 200, 136)[3], 255, "inside the capsule");
    assert_eq!(
        pixel(&lens, 200, 115),
        [0, 0, 0, 0],
        "between notch and capsule"
    );
    assert_eq!(pixel(&lens, 20, 136), [0, 0, 0, 0], "beside the capsule");
}

#[test]
fn a_haze_pales_what_is_behind_and_a_glow_lights_the_bottom_edge() {
    let Some(gpu) = gpu() else { return };
    let source = gpu.source(&solid(600, 300, [90, 90, 90])).unwrap();
    let with = |optics| {
        let placed = Placed { optics, ..placed() };
        gpu.render(&source, placed).unwrap()
    };
    let breve = Style::Breve.recipe().optics;
    let hazy = with(model::glass::Optics { haze: 0.3, ..breve });
    assert!(
        pixel(&hazy, 200, 80)[1] > 110,
        "{:?}",
        pixel(&hazy, 200, 80)
    );
    let plain = with(breve);
    let glowing = with(model::glass::Optics { glow: 0.6, ..breve });
    let bottom = (pixel(&glowing, 200, 157)[1], pixel(&plain, 200, 157)[1]);
    assert!(bottom.0 > bottom.1 + 20, "{bottom:?}");
    // The top of the face, far from any edge facing down, is unchanged.
    assert_eq!(pixel(&glowing, 200, 60), pixel(&plain, 200, 60));
}

#[test]
fn the_thick_glass_turns_up_what_is_above_its_bottom_edge() {
    let Some(gpu) = gpu() else { return };
    // White behind the window down to 30 px above the notch's bottom edge, black below it.
    let source = gpu
        .source(&filled(
            600,
            300,
            |_, y| if y < 150 { [255; 3] } else { [0; 3] },
        ))
        .unwrap();
    let near_edge = |style: Style| {
        let optics = style.recipe().optics;
        let lens = gpu.render(&source, Placed { optics, ..placed() }).unwrap();
        pixel(&lens, 200, 152)[1]
    };
    // The bevel pushes outward, so just above the edge it shows the black there.
    assert!(near_edge(Style::Breve) < 40);
    // The slab and the fold read from further in, so the white above comes down to the edge.
    for style in [Style::Deep, Style::Halo] {
        assert!(near_edge(style) > 80, "{style:?}: {}", near_edge(style));
    }
}

#[test]
fn every_style_draws_its_own_glass() {
    let Some(gpu) = gpu() else { return };
    let stripes = filled(600, 300, |x, y| {
        if (x + y) / 24 % 2 == 0 {
            [40, 120, 240]
        } else {
            [10, 10, 10]
        }
    });
    let source = gpu.source(&stripes).unwrap();
    let drawn: Vec<Image> = Style::ALL
        .into_iter()
        .map(|style| {
            let optics = style.recipe().optics;
            gpu.render(&source, Placed { optics, ..placed() }).unwrap()
        })
        .collect();
    for (at, one) in drawn.iter().enumerate() {
        for other in &drawn[at + 1..] {
            let differing = one
                .bgra
                .chunks(4)
                .zip(other.bgra.chunks(4))
                .filter(|(a, b)| a.iter().zip(b.iter()).any(|(a, b)| a.abs_diff(*b) > 24))
                .count();
            assert!(differing > one.bgra.len() / 4 / 10, "{differing}");
        }
    }
}
