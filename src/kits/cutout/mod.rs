//! The Cutout kit, after Droppy's Remove Background: lifts the subject out of a picture, on this
//! PC. A picture's right-click menu on the ledge or in the stash, the kit's card or its tray
//! menu line (both ask for pictures in the system's dialog) open the notch on its stage: the
//! result over a backdrop of your choice, the original while the picture is held, and Copy and
//! Save. The cutting is `transform::background`'s, on a worker thread; the arithmetic of the
//! backdrops and the crop is `model::cutout`.

mod parts;
mod stage;
mod work;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{Context, PathPromptOptions, RenderImage, Task};

use super::{Card, Effect, Kit, LedgeAction, MenuItem, Stage};
use crate::icons::Icon;
use crate::log::LogErr;
use crate::{Island, icon as pictures, log};
use gpui_glass::controls::Flip;
use model::cutout::Backdrop;
use model::ledge::Item;
use model::transform::Kind;
use work::{Event, Finished};

const MENU: &str = "&Remove background…";
/// At most this many pictures wait at once; more are left out.
const QUEUE: usize = 24;

#[derive(Default)]
pub struct State {
    pictures: Vec<Picture>,
    /// The picture on the stage.
    at: usize,
    backdrop: Backdrop,
    /// Saved and copied results are cropped to the subject.
    crop: bool,
    /// The crop switch, once it has been flipped.
    flip: Option<Flip>,
    /// The picture is held down: the original shows.
    holding: bool,
    /// Hears the worker; dropping it lets the worker's sends fail, which ends it.
    working: Option<Task<()>>,
    cancel: Arc<AtomicBool>,
    /// What the last Copy or Save did, until the next one or another picture.
    said: Option<String>,
}

struct Picture {
    path: PathBuf,
    look: Look,
}

enum Look {
    Waiting,
    Getting(f32),
    Cutting(f32),
    Done(Box<Finished>),
    Failed(String),
}

impl State {
    /// Takes the pictures among `paths` onto the stage and starts on them.
    fn add(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Island>) -> Option<Effect> {
        let fresh: Vec<PathBuf> = paths
            .into_iter()
            .filter(|p| Kind::of(p) == Kind::Image)
            .filter(|p| !self.pictures.iter().any(|q| &q.path == p))
            .take(QUEUE.saturating_sub(self.pictures.len()))
            .collect();
        if fresh.is_empty() {
            return (!self.pictures.is_empty()).then_some(Effect::ShowKits);
        }
        log(&format!("cutout: {} picture(s)", fresh.len()));
        self.at = self.pictures.len();
        self.said = None;
        self.pictures.extend(fresh.into_iter().map(|path| Picture {
            path,
            look: Look::Waiting,
        }));
        self.start(cx);
        Some(Effect::ShowKits)
    }

    /// Runs the worker over the waiting pictures, unless it is running already.
    fn start(&mut self, cx: &mut Context<Island>) {
        if self.working.is_some() {
            return;
        }
        let waiting: Vec<(usize, PathBuf)> = (self.pictures.iter().enumerate())
            .filter(|(_, p)| match p.look {
                Look::Waiting => true,
                Look::Getting(_) | Look::Cutting(_) | Look::Done(_) | Look::Failed(_) => false,
            })
            .map(|(i, p)| (i, p.path.clone()))
            .collect();
        if waiting.is_empty() {
            return;
        }
        self.cancel = Arc::new(AtomicBool::new(false));
        let Some(events) = work::spawn(waiting, Arc::clone(&self.cancel)) else {
            for picture in &mut self.pictures {
                if let Look::Waiting = picture.look {
                    picture.look = Look::Failed("Couldn't start".into());
                }
            }
            return;
        };
        self.working = Some(cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                let alive = this.update(cx, |island, cx| {
                    island.update_kit(cx, |cutout: &mut State, _, cx| {
                        cutout.heard(event, cx);
                        None
                    });
                });
                if alive.is_err() {
                    return;
                }
            }
            this.update(cx, |island, cx| {
                island.update_kit(cx, |cutout: &mut State, _, cx| {
                    cutout.working = None;
                    cutout.start(cx);
                    None
                });
            })
            .log_err();
        }));
    }

    fn heard(&mut self, event: Event, cx: &mut Context<Island>) {
        let (index, look) = match event {
            Event::Getting(index, progress) => (index, Look::Getting(progress)),
            Event::Cutting(index, progress) => (index, Look::Cutting(progress)),
            Event::Done(index, Ok(finished)) => (index, Look::Done(finished)),
            Event::Done(index, Err(err)) => (index, Look::Failed(err)),
        };
        if let Some(picture) = self.pictures.get_mut(index) {
            let old = std::mem::replace(&mut picture.look, look);
            if let Look::Done(finished) = old {
                pictures::forget(finished.images(), cx);
            }
            cx.notify();
        }
    }

    /// Stops the work and lets every picture go.
    fn clear(&mut self, cx: &mut Context<Island>) {
        self.cancel.store(true, Ordering::Relaxed);
        self.working = None;
        let images: Vec<Arc<RenderImage>> = (self.pictures.drain(..))
            .filter_map(|p| match p.look {
                Look::Done(finished) => Some(finished.images()),
                Look::Waiting | Look::Getting(_) | Look::Cutting(_) | Look::Failed(_) => None,
            })
            .flatten()
            .collect();
        pictures::forget(images, cx);
        self.at = 0;
        self.holding = false;
        self.said = None;
    }

    fn current(&self) -> Option<&Picture> {
        self.pictures.get(self.at)
    }

    fn turn(&mut self, by: isize) {
        let count = self.pictures.len() as isize;
        if count > 0 {
            self.at = (self.at as isize + by).rem_euclid(count) as usize;
            self.said = None;
        }
    }

    /// Copies or saves the picture on the stage as it is set up now.
    fn deliver(&mut self, how: work::Deliver, cx: &mut Context<Island>) {
        let Some(Picture {
            path,
            look: Look::Done(finished),
        }) = self.current()
        else {
            return;
        };
        let job = work::Delivery {
            how,
            source: path.clone(),
            cut: Arc::clone(&finished.cut),
            backdrop: self.backdrop,
            crop: self.crop,
        };
        self.said = Some(match how {
            work::Deliver::Copy => "Copying…".into(),
            work::Deliver::Save => "Saving…".into(),
        });
        let done = work::deliver(job);
        cx.spawn(async move |this, cx| {
            let outcome = done.recv().await.unwrap_or_else(|_| Err("Stopped".into()));
            this.update(cx, |island, cx| {
                island.update_kit(cx, |cutout: &mut State, _, cx| {
                    cx.notify();
                    match outcome {
                        Ok(work::Delivered::Copied) => {
                            cutout.said = Some("Copied".into());
                            None
                        }
                        Ok(work::Delivered::Saved(path)) => {
                            cutout.said = Some("Saved beside it, and on the ledge".into());
                            Some(Effect::Park(vec![path]))
                        }
                        Err(err) => {
                            cutout.said = Some(err);
                            None
                        }
                    }
                });
            })
            .log_err();
        })
        .detach();
    }

    /// Asks for pictures in the system's dialog and takes them: the card, the tray icon's menu
    /// line and `--do cutout`.
    pub(crate) fn pick(cx: &mut Context<Island>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Remove background".into()),
        });
        cx.spawn(async move |this, cx| {
            let chosen = match answer.await {
                Ok(Ok(paths)) => paths.unwrap_or_default(),
                Ok(Err(err)) => {
                    log(&format!("cutout: the file dialog failed: {err}"));
                    Vec::new()
                }
                Err(_) => Vec::new(),
            };
            if chosen.is_empty() {
                return;
            }
            this.update(cx, |island, cx| {
                island.update_kit(cx, |cutout: &mut State, _, cx| cutout.add(chosen, cx));
            })
            .log_err();
        })
        .detach();
    }
}

/// Takes `paths` onto the stage, as their right-click menu does: `BREVE_CUTOUT`.
pub(crate) fn open(island: &mut Island, paths: Vec<PathBuf>, cx: &mut Context<Island>) {
    if island.kits.is_on("cutout") {
        island.update_kit(cx, |cutout: &mut State, _, cx| cutout.add(paths, cx));
    } else {
        log("cutout ignored: its kit is off");
    }
}

impl Kit for State {
    fn switched_off(&mut self, cx: &mut Context<Island>) {
        self.clear(cx);
    }

    fn step(&mut self, dt: f32) -> bool {
        (self.flip.as_mut()).is_some_and(|flip| flip.step(dt))
    }

    fn card(&self) -> Option<&dyn Card> {
        Some(self)
    }

    fn stage(&self) -> Option<&dyn Stage> {
        (!self.pictures.is_empty()).then_some(self as &dyn Stage)
    }

    fn unstage(&mut self, cx: &mut Context<Island>) -> Option<Effect> {
        self.clear(cx);
        Some(Effect::Refit)
    }

    fn ledge_actions(&self, items: &[Item]) -> Vec<LedgeAction> {
        if items.iter().any(|item| Kind::of(&item.path) == Kind::Image) {
            vec![LedgeAction {
                label: "Remove &background",
                action: 0,
            }]
        } else {
            Vec::new()
        }
    }

    fn ledge_chosen(
        &mut self,
        _action: u8,
        paths: Vec<PathBuf>,
        cx: &mut Context<Island>,
    ) -> Option<Effect> {
        self.add(paths, cx)
    }

    fn menu(&self) -> Vec<MenuItem> {
        vec![MenuItem {
            label: MENU,
            icon: Icon::RemoveBackground,
            action: 0,
        }]
    }

    fn chosen(&mut self, _action: u8, cx: &mut Context<Island>) -> Option<Effect> {
        Self::pick(cx);
        None
    }
}
