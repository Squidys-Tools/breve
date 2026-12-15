//! The lock screen's picture of one screen, drawn in software: the blurred cover behind, the
//! clock, the player's card and the password field.

use std::time::Duration;

use cosmic_text::Align;
use model::lock::Phase;
use model::lock_layout::{Button, Layout, Rect};
use model::media::{Card, Progress, clock};
use tiny_skia::{Color, GradientStop, LinearGradient, Paint, Pixmap, Point, SpreadMode, Transform};

use super::shapes::{
    Cover, Glyph, backdrop, fill_circle, fill_rounded, glyph, paint_rgba, picture, stroke_rounded,
};
use super::text::{Style, Text};

const WHITE: [u8; 4] = [255, 255, 255, 255];
const GLASS: [u8; 4] = [255, 255, 255, 30];
const RIM: [u8; 4] = [255, 255, 255, 60];

/// What the field shows.
pub(super) struct Field {
    pub phase: Phase,
    pub dots: usize,
    /// Seconds a lockout still has to run.
    pub wait: Option<u64>,
}

pub(super) struct Scene<'a> {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub time: &'a str,
    pub date: &'a str,
    pub card: Option<Card<'a>>,
    pub progress: Option<Progress>,
    pub cover: Option<&'a Cover>,
    pub accent: Option<[u8; 3]>,
    pub hover: Option<Button>,
    pub field: Field,
    /// Whether the clock is the only thing worth saying (nothing is playing).
    pub hint: &'a str,
}

/// The screen's backdrop, kept while neither the picture nor the screen's size changes.
struct Backdrop {
    key: (u64, u32, u32),
    pixmap: Pixmap,
}

/// What a screen's frame is made of apart from the progress, which moves every second: while it
/// holds, the frame is kept and only the progress is drawn over a copy.
#[derive(PartialEq)]
struct Key {
    size: (u32, u32),
    scale: u32,
    cover_id: u64,
    time: String,
    date: String,
    card: Option<CardKey>,
    accent: Option<[u8; 3]>,
    hover: Option<Button>,
    phase: Phase,
    dots: usize,
    wait: Option<u64>,
}

/// The card's words and which buttons work.
#[derive(PartialEq)]
struct CardKey {
    title: String,
    artist: Option<String>,
    playing: bool,
    controls: [bool; 3],
    source: Option<String>,
}

#[derive(Default)]
struct Slot {
    backdrop: Option<Backdrop>,
    base: Option<(Key, Pixmap)>,
}

pub(super) struct Painter {
    text: Text,
    slots: Vec<Slot>,
}

impl Painter {
    pub(super) fn new() -> Self {
        Self {
            text: Text::new(),
            slots: Vec::new(),
        }
    }

    /// The picture of screen number `slot`.
    pub(super) fn paint(&mut self, scene: &Scene, cover_id: u64, slot: usize) -> Option<Pixmap> {
        if self.slots.len() <= slot {
            self.slots.resize_with(slot + 1, Slot::default);
        }
        let key = Key {
            size: (scene.width, scene.height),
            scale: scene.scale.to_bits(),
            cover_id,
            time: scene.time.to_owned(),
            date: scene.date.to_owned(),
            card: scene.card.map(|card| {
                let controls = [
                    card.controls.previous,
                    card.controls.play_pause,
                    card.controls.next,
                ];
                CardKey {
                    title: card.title.to_owned(),
                    artist: card.artist.map(str::to_owned),
                    playing: card.playing,
                    controls,
                    source: card.source.map(str::to_owned),
                }
            }),
            accent: scene.accent,
            hover: scene.hover,
            phase: scene.field.phase,
            dots: scene.field.dots,
            wait: scene.field.wait,
        };
        if self.slots[slot]
            .base
            .as_ref()
            .is_none_or(|(kept, _)| *kept != key)
        {
            let base = self.base(scene, cover_id, slot)?;
            self.slots[slot].base = Some((key, base));
        }
        let (_, base) = self.slots[slot].base.as_ref()?;
        let mut pixmap = base.clone();
        if let (Some(_), Some(progress)) = (scene.card, scene.progress) {
            let layout = Layout::new(
                scene.width as f32 / scene.scale,
                scene.height as f32 / scene.scale,
            );
            self.progress(&mut pixmap, scene, &layout, progress);
        }
        Some(pixmap)
    }

    fn base(&mut self, scene: &Scene, cover_id: u64, slot: usize) -> Option<Pixmap> {
        let (w, h) = (scene.width, scene.height);
        let mut pixmap = self.backdrop(scene, cover_id, slot)?;
        let layout = Layout::new(w as f32 / scene.scale, h as f32 / scene.scale);
        let scaled = |rect: Rect| scale_rect(rect, scene.scale);
        let s = scene.scale;

        let centre = |size: f32, weight: u16, alpha: u8| Style {
            size: size * s,
            weight,
            color: [255, 255, 255, alpha],
            align: Align::Center,
        };
        self.text.line(
            &mut pixmap,
            scene.date,
            scaled(layout.date),
            &centre(layout.date_size, 500, 215),
        );
        self.text.line(
            &mut pixmap,
            scene.time,
            scaled(layout.clock),
            &centre(layout.clock_size, 200, 255),
        );

        if let Some(card) = scene.card {
            self.card(&mut pixmap, scene, &layout, card);
        } else if scene.field.phase == Phase::Resting {
            let hint = scaled(Rect {
                x: 0.0,
                y: h as f32 / s - 64.0,
                w: w as f32 / s,
                h: 24.0,
            });
            let hint_style = centre(14.0 * layout.zoom, 400, 130);
            self.text.line(&mut pixmap, scene.hint, hint, &hint_style);
        }
        self.field(&mut pixmap, scene, scaled(layout.field), layout.zoom);
        Some(pixmap)
    }

    fn backdrop(&mut self, scene: &Scene, cover_id: u64, slot: usize) -> Option<Pixmap> {
        let key = (cover_id, scene.width, scene.height);
        let cached = &mut self.slots[slot].backdrop;
        if cached.as_ref().is_none_or(|kept| kept.key != key) {
            let pixmap = match scene.cover {
                Some(cover) => shaded(backdrop(&cover.pixmap, scene.width, scene.height)?),
                None => plain(scene.width, scene.height)?,
            };
            *cached = Some(Backdrop { key, pixmap });
        }
        cached.as_ref().map(|kept| kept.pixmap.clone())
    }

    fn card(&mut self, pixmap: &mut Pixmap, scene: &Scene, layout: &Layout, card: Card) {
        let px = scene.scale;
        let s = px * layout.zoom;
        let scaled = |rect: Rect| scale_rect(rect, px);
        fill_rounded(pixmap, scaled(layout.card), 32.0 * s, GLASS);
        stroke_rounded(pixmap, scaled(layout.card), 32.0 * s, s, RIM);

        match scene.cover {
            Some(cover) => picture(pixmap, &cover.pixmap, scaled(layout.art), 16.0 * s),
            None => fill_rounded(pixmap, scaled(layout.art), 16.0 * s, [255, 255, 255, 40]),
        }
        let left = |size: f32, weight: u16, alpha: u8| Style {
            size: size * s,
            weight,
            color: [255, 255, 255, alpha],
            align: Align::Left,
        };
        let z = layout.zoom;
        let mut line = Rect {
            h: 30.0 * z,
            ..layout.text
        };
        line.y += 14.0 * z;
        self.text
            .line(pixmap, card.title, scaled(line), &left(21.0, 600, 255));
        line.y += 32.0 * z;
        if let Some(artist) = card.artist {
            self.text
                .line(pixmap, artist, scaled(line), &left(16.0, 400, 185));
        }
        if let Some(source) = card.source {
            line.y += 28.0 * z;
            self.text
                .line(pixmap, source, scaled(line), &left(12.0, 500, 120));
        }

        let bar = scale_rect(layout.bar, px);
        fill_rounded(pixmap, bar, bar.h / 2.0, [255, 255, 255, 56]);
        let on = |enabled: bool| if enabled { WHITE } else { [255, 255, 255, 80] };
        let buttons = [
            (
                layout.previous,
                Glyph::Previous,
                Button::Previous,
                card.controls.previous,
            ),
            (
                layout.play_pause,
                if card.playing {
                    Glyph::Pause
                } else {
                    Glyph::Play
                },
                Button::PlayPause,
                card.controls.play_pause,
            ),
            (layout.next, Glyph::Next, Button::Next, card.controls.next),
        ];
        for (rect, shape, button, enabled) in buttons {
            let rect = scaled(rect);
            if enabled && scene.hover == Some(button) {
                fill_circle(
                    pixmap,
                    rect_centre(rect),
                    rect.w / 2.0 + 4.0 * s,
                    [255, 255, 255, 36],
                );
            }
            let size = if matches!(shape, Glyph::Play | Glyph::Pause) {
                26.0
            } else {
                20.0
            };
            glyph(pixmap, shape, rect_centre(rect), size * s, on(enabled));
        }
    }

    /// How far in the track is, over the bar the frame already has.
    fn progress(
        &mut self,
        pixmap: &mut Pixmap,
        scene: &Scene,
        layout: &Layout,
        progress: Progress,
    ) {
        let s = scene.scale * layout.zoom;
        let bar = scale_rect(layout.bar, scene.scale);
        let fill = Rect {
            w: (bar.w * progress.fraction()).max(bar.h),
            ..bar
        };
        let [r, g, b] = scene.accent.map_or([255, 255, 255], lift);
        fill_rounded(pixmap, fill, bar.h / 2.0, [r, g, b, 255]);
        let times = |align: Align| Style {
            size: 12.0 * s,
            weight: 500,
            color: [255, 255, 255, 150],
            align,
        };
        let row = Rect {
            y: bar.y + bar.h + 4.0 * s,
            h: 16.0 * s,
            ..bar
        };
        self.text
            .line(pixmap, &clock(progress.elapsed), row, &times(Align::Left));
        let remaining = format!("-{}", clock(progress.remaining()));
        self.text
            .line(pixmap, &remaining, row, &times(Align::Right));
    }

    fn field(&mut self, pixmap: &mut Pixmap, scene: &Scene, rect: Rect, zoom: f32) {
        let s = scene.scale * zoom;
        let Field { phase, dots, wait } = &scene.field;
        if *phase == Phase::Resting {
            return;
        }
        let refused = matches!(phase, Phase::Refused { .. });
        fill_rounded(pixmap, rect, rect.h / 2.0, GLASS);
        let rim = if refused { [255, 120, 110, 190] } else { RIM };
        stroke_rounded(pixmap, rect, rect.h / 2.0, s * 1.2, rim);
        let message = match (phase, dots) {
            (Phase::Checking, _) => Some("Checking…".to_owned()),
            (Phase::Refused { .. }, _) => Some(match wait {
                Some(seconds) => format!("Wrong password. Try again in {seconds} s"),
                None => "Wrong password".to_owned(),
            }),
            (Phase::Typing, 0) => Some("Password".to_owned()),
            (Phase::Typing, _) | (Phase::Resting, _) => None,
        };
        if let Some(message) = message {
            let style = Style {
                size: 17.0 * s,
                weight: 400,
                color: [255, 255, 255, 170],
                align: Align::Center,
            };
            self.text.line(pixmap, &message, rect, &style);
            return;
        }
        // Dots, the newest ones when more fit than the field is wide.
        let pitch = 18.0 * s;
        let fits = (((rect.w - 48.0 * s) / pitch) as usize).max(1);
        let shown = (*dots).min(fits);
        let first = rect.x + (rect.w - pitch * shown as f32) / 2.0 + pitch / 2.0;
        for i in 0..shown {
            let x = first + pitch * i as f32;
            fill_circle(pixmap, (x, rect.y + rect.h / 2.0), 5.0 * s, WHITE);
        }
    }
}

fn scale_rect(rect: Rect, scale: f32) -> Rect {
    Rect {
        x: rect.x * scale,
        y: rect.y * scale,
        w: rect.w * scale,
        h: rect.h * scale,
    }
}

fn rect_centre(rect: Rect) -> (f32, f32) {
    rect.center()
}

/// The cover's colour, kept bright enough to read on glass.
fn lift([r, g, b]: [u8; 3]) -> [u8; 3] {
    let brightest = r.max(g).max(b).max(1);
    let factor = (200.0 / f32::from(brightest)).max(1.0);
    [r, g, b].map(|c| (f32::from(c) * factor).min(255.0) as u8)
}

/// The blurred cover under a veil, so white text reads over any art.
fn shaded(mut pixmap: Pixmap) -> Pixmap {
    let (w, h) = (pixmap.width() as f32, pixmap.height() as f32);
    if let Some(veil) = tiny_skia::Rect::from_xywh(0.0, 0.0, w, h) {
        pixmap.fill_rect(
            veil,
            &paint_rgba([0, 0, 0, 105]),
            Transform::identity(),
            None,
        );
    }
    pixmap
}

/// With nothing playing: a quiet dark gradient.
fn plain(width: u32, height: u32) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(width, height)?;
    let shader = LinearGradient::new(
        Point::from_xy(0.0, 0.0),
        Point::from_xy(width as f32, height as f32),
        vec![
            GradientStop::new(0.0, Color::from_rgba8(36, 38, 66, 255)),
            GradientStop::new(1.0, Color::from_rgba8(10, 10, 16, 255)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    )?;
    let paint = Paint {
        shader,
        ..Paint::default()
    };
    let screen = tiny_skia::Rect::from_xywh(0.0, 0.0, width as f32, height as f32)?;
    pixmap.fill_rect(screen, &paint, Transform::identity(), None);
    Some(pixmap)
}

/// Seconds, rounded up, for the field to say how long a lockout has left.
pub(super) fn whole_seconds(left: Duration) -> u64 {
    left.as_secs() + u64::from(left.subsec_nanos() > 0)
}
