//! The lock screen's shapes: rounded rectangles, the player's glyphs and the blurred backdrop.

use model::lock_layout::Rect;
use tiny_skia::{
    FillRule, FilterQuality, Paint, Path, PathBuilder, Pattern, Pixmap, PixmapPaint, SpreadMode,
    Transform,
};

/// A picture as the screen draws it: premultiplied RGBA, from the player's BGRA cover.
pub(super) struct Cover {
    pub(super) pixmap: Pixmap,
}

impl Cover {
    pub(super) fn from_bgra(bytes: &[u8], width: u32, height: u32) -> Option<Self> {
        let mut pixmap = Pixmap::new(width, height)?;
        let data = pixmap.data_mut();
        if bytes.len() < data.len() {
            return None;
        }
        let (target, _) = data.as_chunks_mut::<4>();
        let (source, _) = bytes.as_chunks::<4>();
        for (target, [b, g, r, a]) in target.iter_mut().zip(source) {
            let premultiply = |c: u8| ((u32::from(c) * u32::from(*a) + 127) / 255) as u8;
            *target = [premultiply(*r), premultiply(*g), premultiply(*b), *a];
        }
        Some(Self { pixmap })
    }
}

pub(super) fn paint_rgba([r, g, b, a]: [u8; 4]) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(r, g, b, a);
    paint.anti_alias = true;
    paint
}

pub(super) fn rounded(rect: Rect, radius: f32) -> Option<Path> {
    // A circle's quarter arc as a cubic.
    const ARC: f32 = 0.552_284_7;
    let Rect { x, y, w, h } = rect;
    let r = radius.min(w / 2.0).min(h / 2.0);
    let k = r * ARC;
    let mut path = PathBuilder::new();
    path.move_to(x + r, y);
    path.line_to(x + w - r, y);
    path.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    path.line_to(x + w, y + h - r);
    path.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    path.line_to(x + r, y + h);
    path.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    path.line_to(x, y + r);
    path.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    path.close();
    path.finish()
}

pub(super) fn fill_rounded(pixmap: &mut Pixmap, rect: Rect, radius: f32, color: [u8; 4]) {
    if let Some(path) = rounded(rect, radius) {
        pixmap.fill_path(
            &path,
            &paint_rgba(color),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

pub(super) fn stroke_rounded(
    pixmap: &mut Pixmap,
    rect: Rect,
    radius: f32,
    width: f32,
    color: [u8; 4],
) {
    if let Some(path) = rounded(rect, radius) {
        let stroke = tiny_skia::Stroke {
            width,
            ..tiny_skia::Stroke::default()
        };
        pixmap.stroke_path(
            &path,
            &paint_rgba(color),
            &stroke,
            Transform::identity(),
            None,
        );
    }
}

pub(super) fn fill_circle(pixmap: &mut Pixmap, centre: (f32, f32), radius: f32, color: [u8; 4]) {
    if let Some(path) = PathBuilder::from_circle(centre.0, centre.1, radius) {
        pixmap.fill_path(
            &path,
            &paint_rgba(color),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

/// `source` scaled to fill `rect` (its middle, if the shapes differ), with rounded corners.
pub(super) fn picture(pixmap: &mut Pixmap, source: &Pixmap, rect: Rect, radius: f32) {
    let (w, h) = (source.width() as f32, source.height() as f32);
    let scale = (rect.w / w).max(rect.h / h);
    let transform = Transform::from_translate(
        rect.x + (rect.w - w * scale) / 2.0,
        rect.y + (rect.h - h * scale) / 2.0,
    )
    .pre_scale(scale, scale);
    let paint = Paint {
        shader: Pattern::new(
            source.as_ref(),
            SpreadMode::Pad,
            FilterQuality::Bilinear,
            1.0,
            transform,
        ),
        anti_alias: true,
        ..Paint::default()
    };
    if let Some(path) = rounded(rect, radius) {
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

/// Which glyph a button draws.
#[derive(Clone, Copy)]
pub(super) enum Glyph {
    Previous,
    Next,
    Play,
    Pause,
}

pub(super) fn glyph(
    pixmap: &mut Pixmap,
    glyph: Glyph,
    centre: (f32, f32),
    size: f32,
    color: [u8; 4],
) {
    let (cx, cy) = centre;
    let u = size / 2.0;
    let mut path = PathBuilder::new();
    let triangle = |path: &mut PathBuilder, x: f32, width: f32, flip: f32| {
        path.move_to(x, cy - u * 0.9);
        path.line_to(x + flip * width, cy);
        path.line_to(x, cy + u * 0.9);
        path.close();
    };
    match glyph {
        Glyph::Play => triangle(&mut path, cx - u * 0.5, u * 1.3, 1.0),
        Glyph::Pause => {
            for x in [cx - u * 0.6, cx + u * 0.12] {
                if let Some(bar) = tiny_skia::Rect::from_xywh(x, cy - u * 0.8, u * 0.48, u * 1.6) {
                    path.push_rect(bar);
                }
            }
        }
        Glyph::Previous => {
            triangle(&mut path, cx + u * 0.75, u * 0.9, -1.0);
            triangle(&mut path, cx + u * 0.05, u * 0.9, -1.0);
            if let Some(bar) =
                tiny_skia::Rect::from_xywh(cx - u * 0.95, cy - u * 0.9, u * 0.22, u * 1.8)
            {
                path.push_rect(bar);
            }
        }
        Glyph::Next => {
            triangle(&mut path, cx - u * 0.75, u * 0.9, 1.0);
            triangle(&mut path, cx - u * 0.05, u * 0.9, 1.0);
            if let Some(bar) =
                tiny_skia::Rect::from_xywh(cx + u * 0.73, cy - u * 0.9, u * 0.22, u * 1.8)
            {
                path.push_rect(bar);
            }
        }
    }
    if let Some(path) = path.finish() {
        pixmap.fill_path(
            &path,
            &paint_rgba(color),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

/// The cover, blurred and darkened to the size of the screen. The blur is made small and
/// stretched, since a blur is soft anyway and small is cheap.
pub(super) fn backdrop(cover: &Pixmap, width: u32, height: u32) -> Option<Pixmap> {
    const SMALL: u32 = 160;
    let small_height = (SMALL * height / width.max(1)).max(8);
    let mut small = Pixmap::new(SMALL, small_height)?;
    // The cover is square: it fills the screen's shape from its middle.
    let (cw, ch) = (cover.width() as f32, cover.height() as f32);
    let fill = (SMALL as f32 / cw).max(small_height as f32 / ch);
    let (offset_x, offset_y) = (
        (SMALL as f32 - cw * fill) / 2.0,
        (small_height as f32 - ch * fill) / 2.0,
    );
    // Averaging by block first keeps a sharp cover from shimmering in the shrink.
    let step = (1.0 / fill).max(1.0);
    for y in 0..small_height {
        for x in 0..SMALL {
            let (sx, sy) = ((x as f32 - offset_x) / fill, (y as f32 - offset_y) / fill);
            small.pixels_mut()[(y * SMALL + x) as usize] = average(cover, sx, sy, step)
                .unwrap_or(tiny_skia::PremultipliedColorU8::TRANSPARENT);
        }
    }
    blur(
        small.data_mut(),
        SMALL as usize,
        small_height as usize,
        6,
        3,
    );
    let mut screen = Pixmap::new(width, height)?;
    let scale = width as f32 / SMALL as f32;
    screen.draw_pixmap(
        0,
        0,
        small.as_ref(),
        &PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        },
        Transform::from_scale(scale, height as f32 / small_height as f32),
        None,
    );
    Some(screen)
}

fn average(cover: &Pixmap, x: f32, y: f32, step: f32) -> Option<tiny_skia::PremultipliedColorU8> {
    let (w, h) = (cover.width() as i32, cover.height() as i32);
    let (x0, y0) = (x.floor() as i32, y.floor() as i32);
    let span = step.ceil() as i32;
    let (mut sum, mut count) = ([0u32; 4], 0u32);
    for py in y0.max(0)..(y0 + span).min(h) {
        for px in x0.max(0)..(x0 + span).min(w) {
            let pixel = cover.pixel(px as u32, py as u32)?;
            for (total, value) in
                sum.iter_mut()
                    .zip([pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()])
            {
                *total += u32::from(value);
            }
            count += 1;
        }
    }
    let count = count.max(1);
    let channel = |i: usize| (sum[i] / count) as u8;
    tiny_skia::PremultipliedColorU8::from_rgba(channel(0), channel(1), channel(2), channel(3))
}

/// A box blur of RGBA pixels, `passes` times, `radius` pixels each way.
fn blur(data: &mut [u8], width: usize, height: usize, radius: usize, passes: usize) {
    let mut scratch = vec![0u8; data.len()];
    for _ in 0..passes {
        box_pass(data, &mut scratch, width, height, radius, true);
        box_pass(&scratch, data, width, height, radius, false);
    }
}

fn box_pass(from: &[u8], to: &mut [u8], width: usize, height: usize, radius: usize, across: bool) {
    let (lines, length) = if across {
        (height, width)
    } else {
        (width, height)
    };
    let at = |line: usize, i: usize| {
        if across {
            (line * width + i) * 4
        } else {
            (i * width + line) * 4
        }
    };
    for line in 0..lines {
        for i in 0..length {
            let (low, high) = (i.saturating_sub(radius), (i + radius).min(length - 1));
            let mut sum = [0u32; 4];
            for j in low..=high {
                let base = at(line, j);
                for (total, value) in sum.iter_mut().zip(&from[base..base + 4]) {
                    *total += u32::from(*value);
                }
            }
            let count = (high - low + 1) as u32;
            let base = at(line, i);
            for (target, total) in to[base..base + 4].iter_mut().zip(sum) {
                *target = (total / count) as u8;
            }
        }
    }
}
