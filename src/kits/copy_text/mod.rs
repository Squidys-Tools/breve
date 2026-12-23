//! The Copy text kit, after Droppy's Text Capture: Alt+Shift+T (or the launcher, or the tray icon's
//! menu) holds every display still, and a drag over any of them copies the text under it, read on
//! this PC by the system's own reader (`os::ocr`). A picture on the ledge or in the stash has a menu
//! line for its text too. The rules are in `model::screen_text`; nothing runs while it is not asked.

mod read;
mod view;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::{ClipboardItem, ClipboardKind, Context, RenderImage, Task, WeakEntity, WindowHandle};

use super::{Effect, Kit, LedgeAction, MenuItem};
use crate::icons::Icon;
use crate::kit_shortcut::KitShortcut;
use crate::log::LogErr;
use crate::os::hotkey::Slot;
use crate::os::{self, HWND};
use crate::{Island, log};
use model::glance::{Glance, Key};
use model::hotkey::COPY_TEXT_DEFAULT;
use model::kit_options::{Kind, Opt, Values};
use model::ledge::Item;
use model::screen_text::Area;
use model::transform;
use read::Found;
pub(crate) use read::picture as text_on;
use view::{Said, View};

pub(crate) static SHORTCUT: KitShortcut = KitShortcut::new(
    Slot::CopyText,
    "CopyTextShortcut",
    COPY_TEXT_DEFAULT,
    || SHORTCUT.press(),
);

pub(super) const OPTIONS: &[Opt] = &[Opt {
    key: "breaks",
    label: "Keep line breaks",
    line: "Off, each paragraph is copied as one line",
    kind: Kind::Switch { on: true },
}];

/// Its line in the tray icon's menu.
const MENU: &str = "Copy text from the scr&een";
/// How long a menu or the launcher takes to be gone from the screen after it is chosen from.
const SETTLE: Duration = Duration::from_millis(250);

#[derive(Default)]
pub struct State {
    breaks: bool,
    listening: Option<Task<()>>,
    picking: Option<Picking>,
}

/// The displays held still, from the ask to the copy. Dropping it stops the work, not the windows:
/// [`State::close`] does both.
struct Picking {
    views: Vec<WindowHandle<View>>,
    /// The window in front before, which gets the keyboard back.
    previous: usize,
    /// Opens the views and hears them.
    _hearing: Task<()>,
    reading: Option<Task<()>>,
    _gestures: Paused,
}

/// The jiggle and the top edge, unheard while a drag picks text.
struct Paused;

impl Paused {
    fn new() -> Self {
        os::pause_gestures(true);
        Paused
    }
}

impl Drop for Paused {
    fn drop(&mut self) {
        os::pause_gestures(false);
    }
}

impl Kit for State {
    fn launched(&mut self, cx: &mut Context<Island>) {
        self.listen(cx);
    }

    fn switched_on(&mut self, cx: &mut Context<Island>) {
        self.listen(cx);
    }

    fn switched_off(&mut self, cx: &mut Context<Island>) {
        SHORTCUT.deactivate();
        self.listening = None;
        self.close(cx);
    }

    fn configure(&mut self, values: &Values) {
        self.breaks = values.is_on("breaks");
    }

    fn menu(&self) -> Vec<MenuItem> {
        vec![MenuItem {
            label: MENU,
            icon: Icon::CopyText,
            action: 1,
        }]
    }

    fn chosen(&mut self, _action: u8, cx: &mut Context<Island>) -> Option<Effect> {
        self.ask(cx);
        None
    }

    fn ledge_actions(&self, items: &[Item]) -> Vec<LedgeAction> {
        if pictures(items.iter().map(|item| &item.path)).is_empty() {
            return Vec::new();
        }
        vec![LedgeAction {
            label: "Copy &text",
            action: 1,
        }]
    }

    fn ledge_chosen(
        &mut self,
        _action: u8,
        paths: Vec<PathBuf>,
        cx: &mut Context<Island>,
    ) -> Option<Effect> {
        let paths = pictures(paths.iter());
        let breaks = self.breaks;
        let found = read::on_a_thread(move || read::pictures(&paths, breaks));
        cx.spawn(async move |this, cx| {
            let found = found.recv().await.unwrap_or_else(|_| Err(STOPPED.into()));
            update(&this, cx, |kit, cx| kit.finish(found, cx));
        })
        .detach();
        None
    }
}

/// What is said if a thread ends without an answer.
const STOPPED: &str = "Reading the text stopped";

fn pictures<'a>(paths: impl Iterator<Item = &'a PathBuf>) -> Vec<PathBuf> {
    paths
        .filter(|path| transform::Kind::of(path) == transform::Kind::Image)
        .cloned()
        .collect()
}

/// Reach the kit from one of its tasks.
fn update(
    island: &WeakEntity<Island>,
    cx: &mut gpui::AsyncApp,
    change: impl FnOnce(&mut State, &mut Context<Island>) -> Option<Effect>,
) {
    island
        .update(cx, |island, cx| {
            island.update_kit(cx, |kit: &mut State, _, cx| change(kit, cx));
        })
        .ok();
}

impl State {
    /// Register the shortcut; each press reaches the kit on the UI thread.
    fn listen(&mut self, cx: &mut Context<Island>) {
        let presses = SHORTCUT.activate();
        self.listening = Some(cx.spawn(async move |this, cx| {
            while let Ok(previous) = presses.recv().await {
                update(&this, cx, |kit, cx| {
                    kit.toggle(previous, Duration::ZERO, cx);
                    None
                });
            }
        }));
    }

    /// Asked from a menu, the launcher or `--do copy-text`: what it was chosen from goes first.
    pub(crate) fn ask(&mut self, cx: &mut Context<Island>) {
        self.toggle(os::foreground_window().0 as usize, SETTLE, cx);
    }

    /// Hold the displays still to pick from, or let them go if they are held.
    fn toggle(&mut self, previous: usize, settle: Duration, cx: &mut Context<Island>) {
        if self.close(cx) {
            return;
        }
        let displays = crate::veil::displays(cx);
        let hearing = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(settle).await;
            let areas = displays.iter().map(|(_, area, _)| *area).collect();
            let shots = read::on_a_thread(move || read::screens(areas)).recv().await;
            let shots = match shots.unwrap_or_else(|_| Err(STOPPED.into())) {
                Ok(shots) => shots,
                Err(why) => return update(&this, cx, |kit, cx| kit.finish(Err(why), cx)),
            };
            let (say, said) = async_channel::unbounded();
            for (display, shot) in displays.into_iter().zip(shots) {
                let say = say.clone();
                let opening = cx.update(|cx| {
                    crate::veil::open(cx, display, true, move |window, cx| {
                        View::new(shot, say, window, cx)
                    })
                });
                if let Some(view) = opening.await.log_err() {
                    update(&this, cx, |kit, _| {
                        kit.picking.as_mut()?.views.push(view);
                        None
                    });
                }
            }
            drop(say);
            // It ends too when the last window is closed some other way.
            while let Ok(Said::Picked { picture, area }) = said.recv().await {
                update(&this, cx, |kit, cx| {
                    kit.read(picture, area, cx);
                    None
                });
            }
            update(&this, cx, |kit, cx| {
                kit.close(cx);
                None
            });
        });
        self.picking = Some(Picking {
            views: Vec::new(),
            previous,
            _hearing: hearing,
            reading: None,
            _gestures: Paused::new(),
        });
    }

    fn read(&mut self, picture: Arc<RenderImage>, area: Area, cx: &mut Context<Island>) {
        let breaks = self.breaks;
        let Some(picking) = &mut self.picking else {
            return;
        };
        let found = read::on_a_thread(move || read::part(&picture, area, breaks));
        picking.reading = Some(cx.spawn(async move |this, cx| {
            let found = found.recv().await.unwrap_or_else(|_| Err(STOPPED.into()));
            update(&this, cx, |kit, cx| kit.finish(found, cx));
        }));
    }

    /// Copy what was read, and say so in the notch. The copy comes before the windows go: on
    /// Wayland only a window with the keyboard may set the clipboard.
    fn finish(&mut self, found: Found, cx: &mut Context<Island>) -> Option<Effect> {
        let glance = match found {
            Ok(Some(text)) => {
                log(&format!("copy text: {} letters", text.chars().count()));
                let line = text.lines().next().unwrap_or_default().trim().to_owned();
                let text = match cfg!(windows) {
                    true => text.replace('\n', "\r\n"),
                    false => text,
                };
                cx.write_clipboard(ClipboardKind::Standard, ClipboardItem::new_string(text));
                Glance::TextCopied { line }
            }
            Ok(None) => Glance::NoText {
                why: "No text found there".into(),
            },
            Err(why) => {
                log(&format!("copy text: {why}"));
                Glance::NoText { why }
            }
        };
        self.close(cx);
        Some(Effect::Glance(Key::Text, glance))
    }

    /// Let the displays go; whether they were held.
    fn close(&mut self, cx: &mut Context<Island>) -> bool {
        let Some(picking) = self.picking.take() else {
            return false;
        };
        if !picking.views.is_empty() {
            os::restore_foreground(HWND(picking.previous as *mut _));
        }
        for view in &picking.views {
            // One closed some other way is gone already.
            view.update(cx, |_, window, _| window.remove_window()).ok();
        }
        true
    }
}
