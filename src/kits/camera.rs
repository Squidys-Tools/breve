//! The Camera kit, after Droppy's: a look at yourself before a call. Its card on the Kits page,
//! or its line in the tray icon's menu, fills the open notch with the camera, mirrored. Its close
//! button, the Kits button, turning the page or folding the notch puts it away. The camera runs
//! only while its picture shows: a frame that arrives with the Kits page off screen stops it.
//! The rules are in `model::camera`, the capture in `os::camera`.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, MouseButton, ObjectFit, RenderImage, Task,
    div, img, prelude::*, px, rgb, rgba,
};
use image::RgbaImage;

use super::{Card, Effect, Kit, MenuItem, Stage, keep_press, panel};
use crate::icons::{Icon, icon};
use crate::{Island, config, icon as pictures, os, sheen};
use model::camera::{self, Event, Failure};

/// 16:9, as most webcams send, others cropped to it; the page's padding goes around it.
const PICTURE: (f32, f32) = (480.0, 270.0);
const PAD: f32 = 10.0;
const RADIUS: f32 = 18.0;
const WIDTH: f32 = 184.0;
const MENU: &str = "&Camera";
const CLOSE: f32 = 26.0;

#[derive(Default)]
pub struct State {
    look: Look,
    /// The tray icon's menu asked for it: it starts once the Kits page shows.
    asked: bool,
    /// Hears the camera's thread; dropping it ends the thread at its next frame.
    reading: Option<Task<()>>,
}

#[derive(Default)]
enum Look {
    #[default]
    Off,
    Starting,
    Live(Arc<RenderImage>),
    Failed(Failure),
}

impl State {
    fn start(&mut self, cx: &mut Context<Island>) {
        if self.reading.is_some() {
            return;
        }
        crate::log("camera on");
        let (sender, events) = async_channel::bounded(1);
        match &config::get().fake_camera {
            Some(picture) => fake(picture.clone(), sender),
            None => os::camera::start(sender),
        }
        self.look = Look::Starting;
        self.reading = Some(cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                let alive = this.update(cx, |island, cx| {
                    island.update_kit(cx, |camera: &mut State, visible, cx| {
                        camera.heard(event, visible, cx);
                        None
                    });
                });
                if alive.is_err() {
                    return;
                }
            }
        }));
    }

    /// Put the picture up in the open notch, or away while it is up: the tray icon's menu line
    /// and `--do camera`.
    pub(crate) fn toggle(&mut self, cx: &mut Context<Island>) -> Option<Effect> {
        if self.reading.is_some() {
            return self.unstage(cx);
        }
        self.asked = true;
        Some(Effect::ShowKits)
    }

    fn heard(&mut self, event: Event, visible: bool, cx: &mut Context<Island>) {
        if !visible {
            self.stop(cx);
            return;
        }
        let look = match event {
            Event::Frame(frame) => {
                let Some(buffer) = RgbaImage::from_raw(frame.width, frame.height, frame.pixels)
                else {
                    return;
                };
                Look::Live(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
            }
            Event::Failed(failure) => {
                self.reading = None;
                Look::Failed(failure)
            }
        };
        self.show(look, cx);
        cx.notify();
    }

    /// Put the picture away and let the camera go.
    fn stop(&mut self, cx: &mut Context<Island>) {
        self.asked = false;
        if self.reading.take().is_some() {
            crate::log("camera off");
        }
        self.show(Look::Off, cx);
    }

    /// Take the last frame off the GPU as the next look replaces it.
    fn show(&mut self, look: Look, cx: &mut Context<Island>) {
        if let Look::Live(last) = std::mem::replace(&mut self.look, look) {
            pictures::forget(vec![last], cx);
        }
    }

    /// The picture, or what stands in for it.
    fn picture(&self) -> AnyElement {
        match &self.look {
            Look::Live(frame) => img(Arc::clone(frame))
                .size_full()
                // Else it takes a taller frame's shape and grows past the box, uncropped.
                .aspect_ratio(PICTURE.0 / PICTURE.1)
                .rounded(px(RADIUS))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            Look::Off | Look::Starting => note("Starting the camera…").into_any_element(),
            Look::Failed(failure) => note(said(*failure)).into_any_element(),
        }
    }
}

impl Kit for State {
    fn shown(&mut self, cx: &mut Context<Island>) {
        if std::mem::take(&mut self.asked) {
            self.start(cx);
        }
    }

    fn switched_off(&mut self, cx: &mut Context<Island>) {
        self.stop(cx);
    }

    fn card(&self) -> Option<&dyn Card> {
        Some(self)
    }

    fn stage(&self) -> Option<&dyn Stage> {
        match self.look {
            Look::Off => None,
            Look::Starting | Look::Live(_) | Look::Failed(_) => Some(self),
        }
    }

    fn unstage(&mut self, cx: &mut Context<Island>) -> Option<Effect> {
        self.stop(cx);
        Some(Effect::Refit)
    }

    fn menu(&self) -> Vec<MenuItem> {
        vec![MenuItem {
            label: MENU,
            icon: Icon::Camera,
            action: 0,
        }]
    }

    fn chosen(&mut self, _action: u8, cx: &mut Context<Island>) -> Option<Effect> {
        self.toggle(cx)
    }
}

impl Card for State {
    fn width(&self) -> f32 {
        WIDTH
    }

    fn render(&self, _visible: bool, cx: &mut Context<Island>) -> AnyElement {
        panel::panel()
            .id("camera-card")
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .cursor_pointer()
            .hover(|card| card.bg(rgba(0x1c1c1ce6)))
            .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                cx.stop_propagation();
                this.update_kit(cx, |camera: &mut State, _, cx| {
                    camera.start(cx);
                    Some(Effect::Refit)
                });
            }))
            .child(
                div()
                    .size(px(40.0))
                    .rounded_full()
                    .bg(rgba(0xffffff14))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(Icon::Camera, 20.0, rgb(0xffffff))),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Camera"),
            )
            .child(panel::label("Take a look"))
            .into_any_element()
    }
}

impl Stage for State {
    fn size(&self) -> (f32, f32) {
        (PICTURE.0 + 2.0 * PAD, PICTURE.1 + 2.0 * PAD)
    }

    fn render(&self, cx: &mut Context<Island>) -> AnyElement {
        let close = div()
            .id("camera-close")
            .absolute()
            .top(px(8.0))
            .right(px(8.0))
            .size(px(CLOSE))
            .rounded_full()
            // Under the glass, which it lights.
            .hover(|button| button.bg(rgba(0xffffff66)))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .child(sheen::over_picture())
            .child(icon(Icon::Close, 14.0, rgb(0xffffff)))
            .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                cx.stop_propagation();
                this.update_kit(cx, |camera: &mut State, _, cx| camera.unstage(cx));
            }));
        div()
            .size_full()
            .p(px(PAD))
            .child(
                div()
                    .id("camera")
                    .relative()
                    .w(px(PICTURE.0))
                    .h(px(PICTURE.1))
                    .rounded(px(RADIUS))
                    .bg(rgba(0x000000b3))
                    .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
                    .child(self.picture())
                    .child(close),
            )
            .into_any_element()
    }
}

/// A line in the middle of the picture's place, under the camera's icon.
fn note(text: &'static str) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .px(px(40.0))
        .child(icon(Icon::Camera, 28.0, rgba(0xffffff8c)))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(rgba(0xffffffb3))
                .text_center()
                .child(text),
        )
}

fn said(failure: Failure) -> &'static str {
    match failure {
        Failure::NoCamera => "No camera found",
        #[cfg(windows)]
        Failure::Denied => {
            "Windows keeps desktop apps from the camera: turn on camera access in Privacy & security"
        }
        #[cfg(not(windows))]
        Failure::Denied => "Breve may not open the camera: add yourself to the video group",
        Failure::Busy => "Another app is using the camera",
        Failure::Broken => "The camera stopped",
    }
}

/// `BREVE_FAKE_CAMERA`: the picture as a camera would send it, until the kit stops listening.
fn fake(picture: PathBuf, events: async_channel::Sender<Event>) {
    let spawned = std::thread::Builder::new()
        .name("breve-fake-camera".into())
        .spawn(move || {
            let frame = (image::open(&picture).ok())
                .map(|picture| picture.to_rgb8())
                .and_then(|rgb| camera::rgb(rgb.as_raw(), rgb.width(), rgb.height()));
            let Some(frame) = frame else {
                events.send_blocking(Event::Failed(Failure::Broken)).ok();
                return;
            };
            while events.send_blocking(Event::Frame(frame.clone())).is_ok() {
                std::thread::sleep(Duration::from_millis(100));
            }
        });
    if let Err(err) = spawned {
        crate::log(&format!("fake camera thread: {err}"));
    }
}
