//! The generic headsets' turntables, drawn from each shape's `model.glb` (compiled in, exported
//! by `cargo devices generic`) on a background thread the first time a shape shows at a size,
//! then kept.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{Context, RenderImage};
use image::{Frame, RgbaImage};

use crate::log::log;
use model::headset::Form;
use model::headset::render::{Model, Turntable};

pub type Frames = Rc<[Arc<RenderImage>]>;

#[derive(Clone)]
pub enum Turn {
    Drawing,
    Ready(Frames),
    /// The model doesn't draw; it was logged.
    Failed,
}

#[derive(Default)]
pub struct Art(RefCell<HashMap<(Form, u32), Turn>>);

impl Art {
    /// `form`'s turn at `size` px. The first ask starts drawing it, and redraws the view, which
    /// finds its `Art` with `art`, when the frames are ready.
    pub fn frames<V: 'static>(
        &self,
        form: Form,
        size: u32,
        cx: &mut Context<V>,
        art: fn(&V) -> &Art,
    ) -> Turn {
        let key = (form, size);
        if let Some(turn) = self.0.borrow().get(&key) {
            return turn.clone();
        }
        self.0.borrow_mut().insert(key, Turn::Drawing);
        let drawing = cx
            .background_executor()
            .spawn(async move { draw(form, size) });
        cx.spawn(async move |view, cx| {
            let drawn = drawing.await;
            view.update(cx, |view, cx| {
                let turn = match drawn {
                    Ok(frames) => Turn::Ready(
                        frames
                            .into_iter()
                            .map(|frame| Arc::new(RenderImage::new(vec![Frame::new(frame)])))
                            .collect(),
                    ),
                    Err(err) => {
                        log(&format!("the {} model doesn't draw: {err}", form.slug()));
                        Turn::Failed
                    }
                };
                art(view).0.borrow_mut().insert(key, turn);
                cx.notify();
            })
            .ok();
        })
        .detach();
        Turn::Drawing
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

fn draw(form: Form, size: u32) -> Result<Vec<RgbaImage>, String> {
    let turntable = Turntable::new(Model::parse(model(form))?);
    turntable
        .frames(size)
        .into_iter()
        .map(|mut rgba| {
            // GPUI's images are BGRA.
            for pixel in rgba.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            RgbaImage::from_raw(size, size, rgba)
                .ok_or_else(|| "a frame of the wrong size".to_owned())
        })
        .collect()
}
