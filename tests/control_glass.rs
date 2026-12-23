//! The controls' glass, drawn by this platform's own GPUI renderer (vendor/) and read back: the same
//! scene, and the same expectations, on Windows and Linux. Without a GPU or a desktop to draw with it
//! is skipped, unless `BREVE_LIVE_TESTS` is set (CI). Each run leaves its picture in `target/tmp`.

use gpui::{
    BorderStyle, Bounds, ContentMask, Corners, DevicePixels, Edges, Hsla, Quad, Scene, Size, point,
    rgb, rgba, size,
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

/// As `sheen::glass` paints it.
fn glass(at: [f32; 4], frost: f32) -> Quad {
    Quad {
        border_color: Hsla {
            h: -100.0 - SCALE,
            s: frost,
            l: at[3] / 2.0,
            a: 1.0,
        },
        ..quad(at, rgba(0xffffff05))
    }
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
        scene.insert_primitive(glass(CLEAR, 0.0));
        scene.insert_primitive(glass(FROSTED, 1.0));
        scene.insert_primitive(quad([104.0, 74.0, 12.0, 12.0], rgb(0x00ff00)));
    }
    scene.finish();
    scene
}

fn frame() -> Size<DevicePixels> {
    size(DevicePixels(WIDTH as i32), DevicePixels(HEIGHT as i32))
}

#[cfg(target_os = "linux")]
fn draw(scenes: &[Scene]) -> Drawn {
    use gpui::PlatformHeadlessRenderer;

    let mut renderer = gpui_renderer_wgpu::WgpuHeadlessRenderer::new()?;
    (scenes.iter())
        .map(|scene| Ok(renderer.render_scene_to_image(scene, frame())?))
        .collect()
}

#[cfg(windows)]
fn draw(scenes: &[Scene]) -> Drawn {
    use gpui::WindowBackgroundAppearance;
    use gpui_renderer_d3d11::{D3D11Session, FontRenderingParams};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP,
    };
    use windows::core::w;

    // Never shown: the renderer only needs a window to make its swap chain for.
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            None,
            WS_POPUP,
            0,
            0,
            WIDTH as i32,
            HEIGHT as i32,
            None,
            None,
            None,
            None,
        )
    }?;
    let params = FontRenderingParams {
        gamma_ratios: [0.0; 4],
        grayscale_enhanced_contrast: 1.0,
        subpixel_enhanced_contrast: 0.5,
        is_bgr: false,
    };
    let pictures = D3D11Session::new(true).and_then(|session| {
        let mut renderer = session.create_renderer(window, params)?;
        renderer.resize(frame());
        (scenes.iter())
            .map(|scene| renderer.render_to_image(scene, WindowBackgroundAppearance::Transparent))
            .collect()
    });
    unsafe { DestroyWindow(window) }?;
    Ok(pictures?)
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

#[test]
fn glass_bends_what_is_behind_a_control() {
    let pictures = draw(&[scene(false), scene(true)]);
    let (plain, glassy) = match pictures.as_deref() {
        Ok([plain, glassy]) => (plain, glassy),
        Ok(_) => unreachable!("two scenes make two pictures"),
        Err(error) => {
            let live = std::env::var_os("BREVE_LIVE_TESTS").is_some();
            assert!(!live, "nothing to draw with: {error}");
            eprintln!("skipped, nothing to draw with: {error}");
            return;
        }
    };
    let picture = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("control-glass.png");
    glassy.save(&picture).expect("saving the picture");

    let outside = difference(plain, glassy, [0, 0, WIDTH as u32, 38]);
    assert!(outside < 0.01, "changed outside the glass by {outside}");
    let corner = difference(plain, glassy, [40, 40, 6, 6]);
    assert!(corner < 0.01, "changed past the round corner by {corner}");

    let middle = difference(plain, glassy, [80, 72, 20, 16]);
    assert!(middle < 24.0, "the clear middle is not true: {middle}");
    // The last px are the lit rim; just inside it the stripes are bent out of place.
    let rim = difference(plain, glassy, [44, 72, 12, 16]);
    assert!(rim > 40.0, "the rim hardly bends: {rim}");

    let clear = sharpest(glassy, 60, 76, 100);
    let frosted = sharpest(glassy, 60, 256, 320);
    assert!(clear > 100, "clear glass blurs: {clear}");
    assert!(frosted < 60, "frosted glass is sharp: {frosted}");

    // Both renderers' shaders give the same glass. The clear one's points are where the bend puts
    // a stripe's colour on the other's place.
    let expected = [
        ((52, 60), [244, 225, 185]),
        ((170, 78), [19, 98, 217]),
        ((162, 54), [238, 219, 179]),
        ((62, 110), [18, 95, 209]),
        ((236, 76), [143, 169, 201]),
        ((332, 64), [143, 169, 201]),
    ];
    for ((x, y), colour) in expected {
        let drawn = glassy.get_pixel(x, y).0;
        let near = (0..3).all(|channel| drawn[channel].abs_diff(colour[channel]) <= 6);
        assert!(near, "at {x}, {y}: {drawn:?}, not {colour:?}");
    }

    // Opaque quads are drawn ahead of the rest in a frame with no glass: here, over the glass.
    assert_eq!(glassy.get_pixel(110, 80).0, [0, 255, 0, 255]);
}
