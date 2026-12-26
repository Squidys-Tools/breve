//! The controls' glass, drawn by this platform's own GPUI renderer and read back: the same
//! scene, and the same expectations, on Windows and Linux. Without a GPU or a desktop to draw with it
//! is skipped, unless `BREVE_LIVE_TESTS` is set (CI). Each run leaves its picture in `target/tmp`.

use gpui::{
    BgraImage, BorderStyle, Bounds, ContentMask, Corners, DevicePixels, Edges, Glass, Hsla,
    PaintedGlass, PlatformHeadlessRenderer, Quad, Scene, Size, point, px, rgb, rgba, size,
};
use image::RgbaImage;

type Px = gpui::ScaledPixels;
type Drawn = Result<Vec<RgbaImage>, Box<dyn std::error::Error>>;

const SCALE: f32 = 2.0;
const WIDTH: f32 = 400.0;
const HEIGHT: f32 = 160.0;
/// Two glasses, clear and frosted: x, y, width, height.
const CLEAR: [f32; 4] = [40.0, 40.0, 140.0, 80.0];
const FROSTED: [f32; 4] = [220.0, 40.0, 140.0, 80.0];

fn bounds([x, y, width, height]: [f32; 4]) -> Bounds<Px> {
    Bounds::new(
        point(Px::from(x), Px::from(y)),
        size(Px::from(width), Px::from(height)),
    )
}

fn quad(at: [f32; 4], fill: impl Into<Hsla>) -> Quad {
    let bounds = bounds(at);
    Quad {
        order: 0,
        border_style: BorderStyle::Solid,
        bounds,
        content_mask: ContentMask { bounds },
        background: fill.into().into(),
        border_color: Hsla::default(),
        corner_radii: Corners::default(),
        border_widths: Edges::default(),
    }
}

fn glass(at: [f32; 4], glass: Glass) -> PaintedGlass {
    let bounds = bounds([0.0, 0.0, WIDTH, HEIGHT]);
    let glass = glass.tint(rgba(0xffffff05)).squeeze(0.2);
    PaintedGlass::new(self::bounds(at), ContentMask { bounds }, SCALE, glass)
}

/// Blue stripes on a light ground, 8 px each, with the glasses over them where there are any, and
/// an opaque square drawn after them on the clear one.
fn scene(with_glass: bool) -> Scene {
    let mut scene = Scene::default();
    scene.insert_primitive(quad([0.0, 0.0, WIDTH, HEIGHT], rgb(0xf0e0c0)));
    for at in 0..(WIDTH / 16.0) as usize {
        scene.insert_primitive(quad([at as f32 * 16.0, 0.0, 8.0, HEIGHT], rgb(0x2060c0)));
    }
    if with_glass {
        scene.insert_primitive(glass(CLEAR, Glass::default()));
        scene.insert_primitive(glass(FROSTED, Glass::default().frost(1.0)));
        scene.insert_primitive(quad([104.0, 74.0, 12.0, 12.0], rgb(0x00ff00)));
    }
    scene.finish();
    scene
}

fn frame() -> Size<DevicePixels> {
    size(DevicePixels(WIDTH as i32), DevicePixels(HEIGHT as i32))
}

fn draw(scenes: &[Scene]) -> Drawn {
    #[cfg(target_os = "linux")]
    let mut renderer = gpui_renderer_wgpu::WgpuHeadlessRenderer::new()?;
    #[cfg(windows)]
    let mut renderer = gpui_renderer_d3d11::D3D11HeadlessRenderer::new()?;
    (scenes.iter())
        .map(|scene| picture(&renderer.render_scene_to_image(scene, frame())?))
        .collect()
}

fn picture(drawn: &BgraImage) -> Result<RgbaImage, Box<dyn std::error::Error>> {
    let pixels = (drawn.pixels().iter())
        .flat_map(|&[blue, green, red, alpha]| [red, green, blue, alpha])
        .collect();
    RgbaImage::from_raw(WIDTH as u32, HEIGHT as u32, pixels)
        .ok_or_else(|| "the picture is not the frame's size".into())
}

/// How far apart two pictures are over a box, a channel's average (0 to 255).
fn difference(one: &RgbaImage, other: &RgbaImage, at: [u32; 4]) -> f32 {
    let [left, top, width, height] = at;
    let mut sum = 0u32;
    for y in top..top + height {
        for x in left..left + width {
            let (one, other) = (one.get_pixel(x, y).0, other.get_pixel(x, y).0);
            sum += (0..3)
                .map(|channel| u32::from(one[channel].abs_diff(other[channel])))
                .sum::<u32>();
        }
    }
    sum as f32 / (width * height * 3) as f32
}

/// The most a row's red changes between neighbours: stripes are sharp, a blur of them is not.
fn sharpest(picture: &RgbaImage, y: u32, from: u32, to: u32) -> u8 {
    (from..to)
        .map(|x| {
            let (one, next) = (picture.get_pixel(x, y).0, picture.get_pixel(x + 1, y).0);
            one[0].abs_diff(next[0])
        })
        .max()
        .unwrap_or(0)
}

/// The drawn scenes, or none where there is nothing to draw with.
fn drawn<const N: usize>(scenes: [Scene; N]) -> Option<[RgbaImage; N]> {
    match draw(&scenes) {
        Ok(pictures) => pictures.try_into().ok(),
        Err(error) => {
            let live = std::env::var_os("BREVE_LIVE_TESTS").is_some();
            assert!(!live, "nothing to draw with: {error}");
            eprintln!("skipped, nothing to draw with: {error}");
            None
        }
    }
}

/// The stripes, under `look` filling `at` where there is one.
fn striped(at: [f32; 4], look: Option<Glass>) -> Scene {
    let mut scene = Scene::default();
    scene.insert_primitive(quad([0.0, 0.0, WIDTH, HEIGHT], rgb(0xf0e0c0)));
    for at in 0..(WIDTH / 16.0) as usize {
        scene.insert_primitive(quad([at as f32 * 16.0, 0.0, 8.0, HEIGHT], rgb(0x2060c0)));
    }
    if let Some(look) = look {
        let bounds = bounds([0.0, 0.0, WIDTH, HEIGHT]);
        let look = PaintedGlass::new(self::bounds(at), ContentMask { bounds }, SCALE, look);
        scene.insert_primitive(look);
    }
    scene.finish();
    scene
}

#[test]
fn a_rounded_box_bends_only_its_rim() {
    let at = [40.0, 30.0, 320.0, 100.0];
    let look = Glass::default().corner_radius(px(12.0));
    let Some([plain, glassy]) = drawn([striped(at, None), striped(at, Some(look))]) else {
        return;
    };
    // 16 px in from its sides everything is where it was; a pill's end would bend it there.
    let face = difference(&plain, &glassy, [56, 46, 288, 68]);
    assert!(face < 9.0, "the face bends by {face}");
    let rim = difference(&plain, &glassy, [42, 60, 6, 40]);
    assert!(rim > 25.0, "the rim hardly bends: {rim}");
}

#[test]
fn glass_takes_any_outline() {
    let at = [40.0, 10.0, 320.0, 140.0];
    // An L, in the glass's own logical pixels: down its left side and along its bottom.
    let corners = [
        (0.0, 0.0),
        (54.0, 0.0),
        (54.0, 40.0),
        (160.0, 40.0),
        (160.0, 70.0),
        (0.0, 70.0),
    ];
    let look = Glass::default()
        .outline(corners.map(|(x, y)| point(px(x), px(y))))
        .corner_radius(px(12.0));
    let Some([plain, glassy]) = drawn([striped(at, None), striped(at, Some(look))]) else {
        return;
    };
    let picture = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("outline-glass.png");
    glassy.save(&picture).expect("saving the picture");

    let notch = difference(&plain, &glassy, [180, 12, 170, 40]);
    assert!(notch < 0.5, "glass where the L has none: {notch}");
    let face = difference(&plain, &glassy, [66, 38, 40, 84]);
    assert!(face < 6.0, "the face bends by {face}");
    // The end of each of its arms.
    for side in [[136, 36, 14, 40], [344, 100, 12, 40]] {
        let rim = difference(&plain, &glassy, side);
        assert!(rim > 12.0, "the rim at {side:?} hardly bends: {rim}");
    }
}

#[test]
fn an_outline_of_few_points_is_round() {
    let at = [140.0, 20.0, 120.0, 120.0];
    let round = Glass::default().corner_radius(px(12.0));
    let points = |count: u32| {
        (0..count).map(move |at| {
            let angle = at as f32 / count as f32 * std::f32::consts::TAU;
            point(px(30.0 + 30.0 * angle.cos()), px(30.0 + 30.0 * angle.sin()))
        })
    };
    let few = round.clone().outline(points(16));
    let many = round.outline(points(64));
    let Some([few, many]) = drawn([striped(at, Some(few)), striped(at, Some(many))]) else {
        return;
    };
    let apart = difference(&many, &few, [136, 16, 128, 128]);
    assert!(apart < 1.0, "flat sides: {apart}");
}

#[test]
fn magnifying_widens_what_is_in_the_middle() {
    let at = [100.0, 30.0, 200.0, 100.0];
    let look = Glass::default().corner_radius(px(12.0)).magnify(2.0);
    let Some([plain, glassy]) = drawn([striped(at, None), striped(at, Some(look))]) else {
        return;
    };
    // The stripe from 192 to 200 ends at the middle, so it is drawn from 184.
    let red = |picture: &RgbaImage, x| picture.get_pixel(x, 80).0[0];
    assert!(red(&plain, 188) > 200 && red(&plain, 196) < 60);
    assert!(red(&glassy, 187) < 60 && red(&glassy, 196) < 60);
    assert!(red(&glassy, 204) > 200 && red(&glassy, 212) > 200);
}

#[test]
fn glass_bends_what_is_behind_a_control() {
    let Some([plain, glassy]) = drawn([scene(false), scene(true)]) else {
        return;
    };
    let picture = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("control-glass.png");
    glassy.save(&picture).expect("saving the picture");

    let outside = difference(&plain, &glassy, [0, 0, WIDTH as u32, 28]);
    assert!(
        outside < 0.01,
        "changed out of the shadow's reach by {outside}"
    );
    // Between two stripes: darker just under it than just over it.
    let shadow = |y| i32::from(glassy.get_pixel(108, y).0[1]);
    let (over, under) = (shadow(34), shadow(125));
    assert!(
        under + 15 < over,
        "no shadow: {under} under it, {over} over it"
    );

    // Its middle shows what is under it where it is.
    let middle = difference(&plain, &glassy, [78, 78, 22, 4]);
    assert!(middle < 12.0, "the middle bends by {middle}");
    // The last px are the lit rim; just inside it the stripes are bent out of place.
    let rim = difference(&plain, &glassy, [44, 72, 12, 16]);
    assert!(rim > 40.0, "the rim hardly bends: {rim}");

    let clear = sharpest(&glassy, 60, 76, 100);
    let frosted = sharpest(&glassy, 60, 256, 320);
    assert!(clear > 100, "clear glass blurs: {clear}");
    assert!(frosted < 60, "frosted glass is sharp: {frosted}");

    // Both renderers' shaders give the same glass. The clear one's points are where the bend puts
    // a stripe's colour on the other's place.
    let expected = [
        ((52, 80), [195, 181, 154]),
        ((108, 126), [221, 206, 177]),
        ((70, 80), [30, 96, 196]),
        ((82, 80), [31, 100, 203]),
        ((166, 80), [196, 182, 154]),
        ((226, 80), [112, 137, 169]),
        ((278, 80), [131, 159, 197]),
    ];
    for ((x, y), colour) in expected {
        let drawn = glassy.get_pixel(x, y).0;
        let near = (0..3).all(|channel| drawn[channel].abs_diff(colour[channel]) <= 6);
        assert!(near, "at {x}, {y}: {drawn:?}, not {colour:?}");
    }

    // Opaque quads are drawn ahead of the rest in a frame with no glass: here, over the glass.
    assert_eq!(glassy.get_pixel(110, 80).0, [0, 255, 0, 255]);
}
