//! The generic headsets' turntables, drawn from each shape's `model.glb` (compiled in, exported
//! by `cargo devices generic`) on background threads when a card shows a shape at a size, and
//! released, from memory and the GPU, when the card goes.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use gpui::{Context, RenderImage};
use image::{Frame, RgbaImage};
use rayon::{ThreadPool, ThreadPoolBuilder};

use crate::log::log;
use model::headset::Form;
use model::headset::render::{Model, Turntable};
use model::headset::spin::FRAMES;

/// Frames drawn at a time, in the spin's order: it starts once the first are in, and the rest
/// are drawn faster than it plays them.
const BATCH: usize = 12;

pub type Frames = Rc<[Arc<RenderImage>]>;

#[derive(Clone)]
pub enum Turn {
    Drawing,
    /// The frames drawn so far, from the first.
    Ready(Frames),
    /// The model doesn't draw; it was logged.
    Failed,
}

#[derive(Default)]
pub struct Art {
    turns: RefCell<HashMap<(Form, u32), Turn>>,
    /// Bumped by `release`, so a turn still drawing stops rather than fill the next card's.
    generation: Cell<u64>,
}

impl Art {
    /// `form`'s turn at `size` px. The first ask starts drawing it, and redraws the view, which
    /// finds its `Art` with `art`, as each batch of frames is ready.
    pub fn frames<V: 'static>(
        &self,
        form: Form,
        size: u32,
        cx: &mut Context<V>,
        art: fn(&V) -> &Art,
    ) -> Turn {
        let key = (form, size);
        if let Some(turn) = self.turns.borrow().get(&key) {
            return turn.clone();
        }
        self.turns.borrow_mut().insert(key, Turn::Drawing);
        let generation = self.generation.get();
        cx.spawn(async move |view, cx| {
            let parsed = cx
                .background_executor()
                .spawn(async move { Model::parse(model(form)).map(Turntable::new) })
                .await;
            let drawn = parsed.map(Arc::new);
            for start in (0..FRAMES).step_by(BATCH) {
                let batch = match &drawn {
                    Ok(turntable) => {
                        let turntable = Arc::clone(turntable);
                        let range = start..(start + BATCH).min(FRAMES);
                        cx.background_executor()
                            .spawn(async move { draw(&turntable, range, size) })
                            .await
                    }
                    Err(err) => Err(err.clone()),
                };
                let going = view.update(cx, |view, cx| {
                    let art = art(view);
                    if art.generation.get() != generation {
                        return false;
                    }
                    let mut turns = art.turns.borrow_mut();
                    let (turn, going) = match batch {
                        Ok(images) => {
                            let mut frames = match turns.get(&key) {
                                Some(Turn::Ready(frames)) => frames.to_vec(),
                                Some(Turn::Drawing | Turn::Failed) | None => Vec::new(),
                            };
                            frames.extend(images);
                            (Turn::Ready(frames.into()), true)
                        }
                        Err(err) => {
                            log(&format!("the {} model doesn't draw: {err}", form.slug()));
                            (Turn::Failed, false)
                        }
                    };
                    turns.insert(key, turn);
                    cx.notify();
                    going
                });
                if !going.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        Turn::Drawing
    }

    /// Forget every turn, and take its frames off the GPU; one still drawing stops.
    pub fn release<V>(&self, cx: &mut Context<V>) {
        self.generation.set(self.generation.get() + 1);
        for (_, turn) in self.turns.borrow_mut().drain() {
            if let Turn::Ready(frames) = turn {
                for frame in frames.iter() {
                    cx.drop_image(Arc::clone(frame), None);
                }
            }
        }
    }
}

fn model(form: Form) -> &'static [u8] {
    match form {
        Form::StemBuds => include_bytes!("../../devices/generic/stem-buds/model.glb"),
        Form::Buds => include_bytes!("../../devices/generic/buds/model.glb"),
        Form::OverEar => include_bytes!("../../devices/generic/over-ear/model.glb"),
        Form::Speaker => include_bytes!("../../devices/generic/speaker/model.glb"),
    }
}

/// The threads frames are drawn on: all but two of the cores, so the UI thread and the
/// compositor keep theirs and the spin plays every display frame while the rest draw.
fn pool() -> Result<&'static ThreadPool, String> {
    static POOL: OnceLock<Result<ThreadPool, String>> = OnceLock::new();
    let threads = std::thread::available_parallelism().map_or(1, |cores| cores.get());
    POOL.get_or_init(|| {
        ThreadPoolBuilder::new()
            .num_threads(threads.saturating_sub(2).max(1))
            .thread_name(|index| format!("turntable {index}"))
            .build()
            .map_err(|err| err.to_string())
    })
    .as_ref()
    .map_err(Clone::clone)
}

fn draw(
    turntable: &Turntable,
    range: Range<usize>,
    size: u32,
) -> Result<Vec<Arc<RenderImage>>, String> {
    pool()?
        .install(|| turntable.frames(range, size))
        .into_iter()
        .map(|mut rgba| {
            // GPUI's images are BGRA.
            for pixel in rgba.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            let frame = RgbaImage::from_raw(size, size, rgba)
                .ok_or_else(|| "a frame of the wrong size".to_owned())?;
            Ok(Arc::new(RenderImage::new(vec![Frame::new(frame)])))
        })
        .collect()
}
