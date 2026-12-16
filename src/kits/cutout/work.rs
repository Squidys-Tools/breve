//! The Cutout kit's threads: one cuts the waiting pictures out in turn and makes their
//! previews, and each Copy or Save puts a result together at full size on a thread of its own.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use gpui::RenderImage;
use image::imageops::{self, FilterType};
use image::{Frame, RgbaImage};

use crate::log;
use crate::log::LogErr;
use crate::os::paste::{self, Data};
use crate::transform::{background, beside};
use model::cutout::{self, Backdrop};
use model::dib::{self, Rgba};
use model::transform::Action;

/// The previews' longest side in pixels: the stage's picture at twice its size, for dense
/// screens.
const PREVIEW: u32 = 880;
/// A cropped result keeps this share of the subject's longer side around it.
const MARGIN: f32 = 0.04;

pub(super) enum Event {
    /// Fetching the model before the first picture, 0..1.
    Getting(usize, f32),
    Cutting(usize, f32),
    Done(usize, Result<Box<Finished>, String>),
}

/// A picture cut out: the result at full size, and what the stage shows of it.
pub(super) struct Finished {
    pub(super) cut: Arc<background::Cut>,
    /// The result over each of `Backdrop::ALL`, in that order, preview-sized.
    pub(super) previews: Vec<Arc<RenderImage>>,
    pub(super) original: Arc<RenderImage>,
}

impl Finished {
    pub(super) fn preview(&self, backdrop: Backdrop) -> Option<&Arc<RenderImage>> {
        let at = Backdrop::ALL.iter().position(|b| *b == backdrop)?;
        self.previews.get(at)
    }

    pub(super) fn images(&self) -> Vec<Arc<RenderImage>> {
        let mut all = self.previews.clone();
        all.push(Arc::clone(&self.original));
        all
    }
}

/// Starts cutting `pictures` (each with its place on the stage) out, one after another.
pub(super) fn spawn(
    pictures: Vec<(usize, PathBuf)>,
    cancel: Arc<AtomicBool>,
) -> Option<async_channel::Receiver<Event>> {
    let (sender, events) = async_channel::unbounded();
    let spawned = std::thread::Builder::new()
        .name("breve-cutout".into())
        .spawn(move || {
            let _model = background::hold();
            for (index, path) in pictures {
                let send = |event| sender.send_blocking(event).is_ok();
                let outcome = one(index, &path, &send, &cancel);
                if !send(Event::Done(index, outcome)) {
                    return;
                }
            }
        });
    match spawned {
        Ok(_) => Some(events),
        Err(err) => {
            log(&format!("cutout: no thread: {err}"));
            None
        }
    }
}

/// Progress is sent only when it moves by a percent, so the stage redraws a hundred times at
/// most.
fn one(
    index: usize,
    path: &std::path::Path,
    send: &dyn Fn(Event) -> bool,
    cancel: &AtomicBool,
) -> Result<Box<Finished>, String> {
    let said = |err: std::io::Error| {
        log(&format!("cutout: {}: {err}", path.display()));
        err.to_string()
    };
    if background::model_status() != background::ModelStatus::Ready {
        let last = std::sync::Mutex::new(-1);
        background::download(
            &|f| throttled(&last, f, |f| send(Event::Getting(index, f))),
            cancel,
        )
        .map_err(said)?;
    }
    let last = std::sync::Mutex::new(-1);
    let cut = background::cut(
        path,
        &|f| throttled(&last, f, |f| send(Event::Cutting(index, f))),
        cancel,
    )
    .map_err(said)?;
    let (w, h) = small_size(cut.width, cut.height);
    let original = imageops::resize(&cut.original, w, h, FilterType::Triangle);
    let subject = imageops::resize(&cut.subject, w, h, FilterType::Triangle);
    let previews = Backdrop::ALL
        .iter()
        .map(|backdrop| {
            let mut pixels = cutout::compose(
                subject.as_raw(),
                original.as_raw(),
                w as usize,
                h as usize,
                *backdrop,
            );
            if let Backdrop::Clear = backdrop {
                checker(&mut pixels, w as usize);
            }
            render(pixels, w, h)
        })
        .collect::<Option<Vec<_>>>()
        .ok_or("Couldn't draw it")?;
    let original = render(original.into_raw(), w, h).ok_or("Couldn't draw it")?;
    Ok(Box::new(Finished {
        cut: Arc::new(cut),
        previews,
        original,
    }))
}

fn throttled(last: &std::sync::Mutex<i32>, f: f32, send: impl Fn(f32) -> bool) {
    let percent = (f * 100.0) as i32;
    let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
    if percent != *last {
        *last = percent;
        send(f);
    }
}

fn small_size(w: u32, h: u32) -> (u32, u32) {
    let scale = (PREVIEW as f32 / w.max(h) as f32).min(1.0);
    (
        ((w as f32 * scale).round() as u32).max(1),
        ((h as f32 * scale).round() as u32).max(1),
    )
}

/// A transparent result over the grey checkerboard editors show transparency with.
fn checker(pixels: &mut [u8], w: usize) {
    const CELL: usize = 12;
    for (i, p) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i % w, i / w);
        let grey = if (x / CELL + y / CELL).is_multiple_of(2) {
            72.0
        } else {
            52.0
        };
        let a = p[3] as f32 / 255.0;
        for c in &mut p[..3] {
            *c = (*c as f32 * a + grey * (1.0 - a)).round() as u8;
        }
        p[3] = 255;
    }
}

/// Straight RGBA as GPUI draws it, BGRA.
fn render(mut pixels: Vec<u8>, w: u32, h: u32) -> Option<Arc<RenderImage>> {
    for p in pixels.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    let buffer = RgbaImage::from_raw(w, h, pixels)?;
    Some(Arc::new(RenderImage::new(vec![Frame::new(buffer)])))
}

#[derive(Clone, Copy)]
pub(super) enum Deliver {
    Copy,
    Save,
}

pub(super) struct Delivery {
    pub(super) how: Deliver,
    pub(super) source: PathBuf,
    pub(super) cut: Arc<background::Cut>,
    pub(super) backdrop: Backdrop,
    pub(super) crop: bool,
}

pub(super) enum Delivered {
    Copied,
    Saved(PathBuf),
}

/// Puts the result together at full size and copies or saves it, on a thread of its own: the
/// clipboard waits on other apps.
pub(super) fn deliver(job: Delivery) -> async_channel::Receiver<Result<Delivered, String>> {
    let (sender, done) = async_channel::bounded(1);
    let spawned = std::thread::Builder::new()
        .name("breve-cutout-save".into())
        .spawn(move || {
            sender.send_blocking(run(job)).log_err();
        });
    if let Err(err) = spawned {
        log(&format!("cutout: no thread: {err}"));
    }
    done
}

fn run(job: Delivery) -> Result<Delivered, String> {
    let cut = &job.cut;
    let (w, h) = (cut.width as usize, cut.height as usize);
    let mut pixels = cutout::compose(
        cut.subject.as_raw(),
        cut.original.as_raw(),
        w,
        h,
        job.backdrop,
    );
    let (mut width, mut height) = (cut.width, cut.height);
    if job.crop
        && let Some(rect) = cutout::subject_box(cut.subject.as_raw(), w, h, MARGIN)
    {
        pixels = cutout::crop(&pixels, w, rect);
        (width, height) = (rect.w as u32, rect.h as u32);
    }
    match job.how {
        Deliver::Copy => {
            let dib = dib::encode(&Rgba {
                width,
                height,
                pixels,
            });
            if paste::put(&Data::Dib(dib)) {
                Ok(Delivered::Copied)
            } else {
                Err("Couldn't copy it".into())
            }
        }
        Deliver::Save => {
            let image = RgbaImage::from_raw(width, height, pixels).ok_or("Couldn't save it")?;
            let saved = beside(&job.source, Action::RemoveBackground, "png", |out| {
                background::save_png(image, out)
            })
            .map_err(|err| {
                log(&format!("cutout: save: {err}"));
                err.to_string()
            })?;
            saved
                .into_iter()
                .next()
                .map(Delivered::Saved)
                .ok_or("Couldn't save it".into())
        }
    }
}
