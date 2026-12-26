//! The Audio card, after Droppy's Audio Control: a row per app playing through the output
//! device, with its icon, its name and level over a thin volume bar, and a mute button. The list is
//! `model::mixer`; the sessions come from `os::mixer`'s thread, which starts when the kit is
//! switched on or the open notch first opens with it on, stops when it is switched off, and costs nothing
//! between events.

use std::sync::Arc;

use gpui::{
    AnyElement, ClickEvent, Context, FontWeight, MouseButton, RenderImage, Task, div, img,
    prelude::*, px, rgb, rgba,
};

use super::{Card, Kit, keep_press};
use crate::icons::{self, Icon};
use crate::log::LogErr;
use crate::os::mixer::{Event, Watch};
use crate::{Island, icon};
use gpui_glass::controls::{Track, slider};
use model::mixer::{App, Mixer};

const WIDTH: f32 = 240.0;
const ROW: f32 = 42.0;
const ICON: f32 = 24.0;
const BUTTON: f32 = 24.0;
const GAP: f32 = 10.0;
/// The name and the bar under it take what the icon and the button leave.
const MIDDLE: f32 = WIDTH - ICON - BUTTON - 2.0 * GAP;
const DIM: u32 = 0xffffff80;
const FILL: u32 = 0xffffffeb;
const MUTED_FILL: u32 = 0xffffff4d;

#[derive(Default)]
pub struct State {
    mixer: Mixer<Arc<RenderImage>>,
    listening: Option<Listening>,
}

/// The sessions' thread and the task bringing its events in; dropping it stops both.
struct Listening {
    watch: Watch,
    _events: Task<()>,
}

impl State {
    /// Start the sessions' thread, unless it runs already.
    fn listen(&mut self, cx: &mut Context<Island>) {
        if self.listening.is_some() {
            return;
        }
        let (sender, events) = async_channel::unbounded();
        let task = cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                let heard = this.update(cx, |island, cx| {
                    island.update_kit(cx, |audio: &mut State, visible, cx| {
                        audio.hear(event, visible, cx);
                        None
                    });
                });
                if heard.is_err() {
                    break;
                }
            }
        });
        self.listening = Some(Listening {
            watch: Watch::start(sender),
            _events: task,
        });
    }

    fn hear(&mut self, event: Event, visible: bool, cx: &mut Context<Island>) {
        let changed = match event {
            Event::Added(session, picture) => {
                icon::forget(self.mixer.add(session, picture).into_iter().collect(), cx);
                true
            }
            Event::Changed { id, volume, muted } => self.mixer.changed(&id, volume, muted),
            Event::Gone(id) => match self.mixer.remove(&id) {
                Some(picture) => {
                    icon::forget(picture.into_iter().collect(), cx);
                    true
                }
                None => false,
            },
        };
        if changed && visible {
            cx.notify();
        }
    }

    fn apply(&self, key: &str, set: Option<(f32, bool)>, cx: &mut Context<Island>) {
        if let Some((volume, muted)) = set
            && let Some(listening) = &self.listening
        {
            listening.watch.set(key, volume, muted);
            cx.notify();
        }
    }

    fn draw(&self, cx: &mut Context<Island>) -> AnyElement {
        let apps = self.mixer.apps();
        let card = div()
            .id("audio")
            .size_full()
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, cx.listener(keep_press));
        if apps.is_empty() {
            return card
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .child(icons::icon(Icon::VolumeHigh, 22.0, rgba(DIM)))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgba(DIM))
                        .child("No apps playing"),
                )
                .into_any_element();
        }
        let rows: Vec<_> = (apps.iter().enumerate())
            .map(|(i, app)| row(i, app, cx))
            .collect();
        card.overflow_y_scroll()
            .on_scroll(super::page::keep_wheel)
            .when(apps.len() < 3, |card| card.justify_center())
            .children(rows)
            .into_any_element()
    }
}

impl Kit for State {
    /// Listen, or catch up with a change of output device.
    fn shown(&mut self, cx: &mut Context<Island>) {
        match &self.listening {
            Some(listening) => listening.watch.refresh(),
            None => self.listen(cx),
        }
    }

    fn switched_on(&mut self, cx: &mut Context<Island>) {
        self.listen(cx);
    }

    /// The thread stops and the list goes.
    fn switched_off(&mut self, cx: &mut Context<Island>) {
        self.listening = None;
        let pictures = std::mem::take(&mut self.mixer).into_pictures();
        icon::forget(pictures, cx);
    }

    fn card(&self) -> Option<&dyn Card> {
        Some(self)
    }
}

impl Card for State {
    fn width(&self) -> f32 {
        WIDTH
    }

    fn render(&self, _visible: bool, cx: &mut Context<Island>) -> AnyElement {
        self.draw(cx)
    }
}

/// One app: its icon, its name and level over its bar, and the mute button.
fn row(
    i: usize,
    app: &App<Arc<RenderImage>>,
    cx: &mut Context<Island>,
) -> impl IntoElement + use<> {
    let picture = match &app.picture {
        Some(picture) => img(picture.clone()).size(px(ICON)).into_any_element(),
        None => icons::icon(Icon::VolumeHigh, ICON - 6.0, rgba(DIM)).into_any_element(),
    };
    let level = if app.muted { 0.0 } else { app.volume };
    let island = cx.weak_entity();
    let key = app.key.clone();
    let track = Track {
        thickness: 5.0,
        fill: rgba(if app.muted { MUTED_FILL } else { FILL }),
        knob: false,
    };
    let shown = if app.muted { app.volume } else { level };
    let slide = slider(
        ("audio-volume", i),
        shown,
        MIDDLE,
        track,
        move |volume, _, cx| {
            island
                .update(cx, |island, cx| {
                    island.update_kit(cx, |audio: &mut State, _, cx| {
                        let set = audio.mixer.slide(&key, volume);
                        audio.apply(&key, set, cx);
                        None
                    });
                })
                .log_err();
        },
    );
    let glyph = match level {
        _ if app.muted => Icon::VolumeMute,
        0.0 => Icon::VolumeOff,
        l if l < 0.5 => Icon::VolumeLow,
        _ => Icon::VolumeHigh,
    };
    let key = app.key.clone();
    let mute = div()
        .id(("audio-mute", i))
        .size(px(BUTTON))
        .flex_shrink_0()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(app.muted, |button| button.bg(rgba(0xffffff1f)))
        .hover(|style| style.bg(rgba(0xffffff29)))
        .child(icons::icon(
            glyph,
            13.0,
            if app.muted { rgba(DIM) } else { rgb(0xffffff) },
        ))
        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
            cx.stop_propagation();
            this.update_kit(cx, |audio: &mut State, _, cx| {
                let set = audio.mixer.toggle_mute(&key);
                audio.apply(&key, set, cx);
                None
            });
        }));
    let percent = match app.muted {
        true => "Muted".to_string(),
        false => format!("{}%", (level * 100.0).round() as u32),
    };
    let label = div()
        .w(px(MIDDLE))
        .flex()
        .flex_row()
        .items_baseline()
        .justify_between()
        .gap(px(6.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                // Not `truncate`: GPUI keeps a no-wrap text's first measure, so it would never cut.
                .line_clamp(1)
                .text_ellipsis()
                .child(app.name.clone()),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(10.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgba(DIM))
                .child(percent),
        );
    div()
        .h(px(ROW))
        .flex_shrink_0()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(GAP))
        .child(div().size(px(ICON)).flex_shrink_0().child(picture))
        .child(
            div()
                .w(px(MIDDLE))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(1.0))
                .child(label)
                .child(slide),
        )
        .child(mute)
}
