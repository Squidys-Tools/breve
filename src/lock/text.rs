//! Text for the lock screen: shaped by cosmic-text, blended straight into a pixmap.

use cosmic_text::{
    Align, Attrs, Buffer, Color, Ellipsize, EllipsizeHeightLimit, Family, FontSystem, Metrics,
    Shaping, SwashCache, Weight, Wrap,
};
use model::lock_layout::Rect;
use tiny_skia::Pixmap;

/// Loaded when the screen locks and dropped with it: finding the system's fonts costs a moment
/// that nothing waits on, and nothing is kept running for it.
pub(super) struct Text {
    fonts: FontSystem,
    swash: SwashCache,
    /// The desktop's sans-serif. The generic name isn't enough: cosmic-text resolves it through
    /// a fixed family that is usually missing, and then picks whatever matches the weight, an
    /// emoji font included.
    family: String,
}

/// What fontconfig names for `sans-serif`, if the system has fontconfig and the font is here.
fn desktop_sans(fonts: &FontSystem) -> Option<String> {
    let output = std::process::Command::new("fc-match")
        .args(["-f", "%{family[0]}", "sans-serif"])
        .output()
        .ok()?;
    let name = String::from_utf8(output.stdout).ok()?;
    let name = name.trim();
    fonts
        .db()
        .faces()
        .any(|face| face.families.iter().any(|(family, _)| family == name))
        .then(|| name.to_owned())
}

pub(super) struct Style {
    pub size: f32,
    pub weight: u16,
    pub color: [u8; 4],
    pub align: Align,
}

impl Text {
    pub(super) fn new() -> Self {
        let fonts = FontSystem::new();
        let family = desktop_sans(&fonts).unwrap_or_else(|| "DejaVu Sans".to_owned());
        Self {
            fonts,
            swash: SwashCache::new(),
            family,
        }
    }

    /// One line of `text` in `area`, cut with an ellipsis where it doesn't fit and centred
    /// vertically; returns the width it took.
    pub(super) fn line(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        area: Rect,
        style: &Style,
    ) -> f32 {
        let metrics = Metrics::new(style.size, style.size * 1.2);
        let mut buffer = Buffer::new(&mut self.fonts, metrics);
        buffer.set_wrap(Wrap::None);
        buffer.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
        buffer.set_size(Some(area.w), Some(area.h.max(metrics.line_height)));
        let attrs = Attrs::new()
            .family(Family::Name(&self.family))
            .weight(Weight(style.weight));
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        let width = buffer
            .layout_runs()
            .map(|run| run.line_w)
            .fold(0.0_f32, f32::max)
            .min(area.w);
        let left = match style.align {
            Align::Center => (area.w - width) / 2.0,
            Align::Right | Align::End => area.w - width,
            Align::Left | Align::Justified => 0.0,
        };
        let top = (area.h - metrics.line_height) / 2.0;
        let (origin_x, origin_y) = (
            (area.x + left).round() as i32,
            (area.y + top).round() as i32,
        );
        let [r, g, b, a] = style.color;
        let (w, h) = (pixmap.width() as i32, pixmap.height() as i32);
        let data = pixmap.data_mut();
        buffer.draw(
            &mut self.fonts,
            &mut self.swash,
            Color::rgba(r, g, b, a),
            |x, y, rect_w, rect_h, color| {
                for py in (origin_y + y).max(0)..(origin_y + y + rect_h as i32).min(h) {
                    for px in (origin_x + x).max(0)..(origin_x + x + rect_w as i32).min(w) {
                        blend(&mut data[(py * w + px) as usize * 4..][..4], color);
                    }
                }
            },
        );
        width
    }
}

/// `color` over a premultiplied RGBA pixel.
fn blend(pixel: &mut [u8], color: Color) {
    let alpha = f32::from(color.a()) / 255.0;
    if alpha <= 0.0 {
        return;
    }
    let keep = 1.0 - alpha;
    let source = [color.r(), color.g(), color.b()];
    for (channel, value) in pixel.iter_mut().zip(source) {
        *channel = (f32::from(value) * alpha + f32::from(*channel) * keep).round() as u8;
    }
    pixel[3] = (255.0 * alpha + f32::from(pixel[3]) * keep).round() as u8;
}
