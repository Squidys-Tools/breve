//! Sending files to a phone or another computer that has LocalSend (<https://localsend.org>) open. A
//! chip's menu, the stash's, or `breve --do localsend` opens a panel that lists the devices
//! nearby and sends to the one picked. It takes the focus and stands in Transform's corner, as
//! that panel does. `model::localsend` knows the protocol; here `search` finds the devices,
//! `send` hands the files over and `connection` is the TLS under both. `receive` is the other way.

mod connection;
mod identity;
pub(crate) mod receive;
mod search;
mod send;
mod view;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, App, AsyncApp, Bounds, Context, FocusHandle, Global, KeyDownEvent,
    TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowOptions,
    point, prelude::*, px, size,
};

use crate::os::HWND;
use crate::{frame, log, os};
use connection::Stop;
use search::{Found, Search};
use send::{Event, Outcome};

const WIDTH: f32 = 340.0;
/// Before it is measured.
const HEIGHT: f32 = 200.0;
/// From the work area's edges.
const MARGIN: f32 = 16.0;
const RADIUS: f32 = 22.0;
/// How long the good news stays up.
const LINGER: Duration = Duration::from_secs(4);

struct Open(WindowHandle<Panel>);

impl Global for Open {}

enum State {
    /// The list of devices, and the search that fills it.
    Choosing {
        _search: Search,
    },
    Sending {
        to: Found,
        /// `None` until the other person takes the files.
        progress: Option<f32>,
        stop: Arc<Stop>,
    },
    Pin {
        to: Found,
        typed: String,
        wrong: bool,
    },
    Sent {
        to: Found,
        took: usize,
        of: usize,
    },
    Failed {
        to: Found,
        why: String,
    },
}

pub struct Panel {
    paths: Vec<PathBuf>,
    devices: Vec<Found>,
    /// The device the arrow keys are on.
    at: usize,
    state: State,
    focus: FocusHandle,
    height: f32,
    window: AnyWindowHandle,
}

fn rounded(width: i32, height: i32, scale: f32) -> os::Clip {
    os::Clip::Rounded {
        width,
        height,
        radius: (RADIUS * scale).round() as i32,
    }
}

/// Open the panel to send `paths`, or give them to the one that is open, unless it is sending.
pub fn open(cx: &mut App, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    if let Some(handle) = cx.try_global::<Open>().map(|open| open.0)
        && handle
            .update(cx, |panel, window, cx| {
                panel.replace(paths.clone(), cx);
                if let Some(hwnd) = os::hwnd_of(window) {
                    os::raise(hwnd);
                }
            })
            .is_ok()
    {
        return;
    }
    let Some((_, work, scale)) = os::cursor_monitor() else {
        return;
    };
    log(&format!("localsend {} paths", paths.len()));
    let physical = |v: f32| (v * scale).round() as i32;
    let logical = |v: i32| px(v as f32 / scale);
    let (w, h) = (physical(WIDTH), physical(HEIGHT));
    let x = work.right - physical(MARGIN) - w;
    let y = work.bottom - physical(MARGIN) - h;
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(logical(x), logical(y)),
            size(logical(w), logical(h)),
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("LocalSend".into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        focus: true,
        show: true,
        kind: os::free_kind(point(logical(x), logical(y))),
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        window_min_size: Some(size(px(1.0), px(1.0))),
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        if let Some(hwnd) = os::hwnd_of(window) {
            os::apply_focus_styles(hwnd);
            os::raise(hwnd);
            let raw = hwnd.0 as usize;
            cx.defer(move |_| {
                let hwnd = HWND(raw as *mut _);
                os::move_window(hwnd, x, y, w, h, true);
                os::set_clip(hwnd, rounded(w, h, scale));
            });
        }
        let panel = cx.new(|cx| {
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            Panel {
                paths,
                devices: Vec::new(),
                at: 0,
                state: Panel::look(cx),
                focus,
                height: HEIGHT,
                window: window.window_handle(),
            }
        });
        let weak = panel.downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            weak.update(cx, |panel, _| panel.stop()).ok();
            true
        });
        panel
    });
    frame::when_open(cx, opened, |opened, cx| match opened {
        Ok(handle) => cx.set_global(Open(handle)),
        Err(err) => eprintln!("breve: could not open LocalSend: {err}"),
    });
}

impl Panel {
    /// Start looking for devices. Each one found joins the list, or updates the one it is.
    fn look(cx: &mut Context<Self>) -> State {
        let (search, found) = search::start();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            while let Ok(device) = found.recv().await {
                if this.update(cx, |this, cx| this.found(device, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        State::Choosing { _search: search }
    }

    fn found(&mut self, found: Found, cx: &mut Context<Self>) {
        let known = (self.devices.iter_mut()).find(|known| known.fingerprint == found.fingerprint);
        match known {
            Some(known) if known.host == found.host && known.device == found.device => return,
            Some(known) => *known = found,
            None => {
                log(&format!("localsend found {}", found.device.name));
                self.devices.push(found);
            }
        }
        cx.notify();
    }

    fn sending(&self) -> bool {
        matches!(self.state, State::Sending { .. })
    }

    fn replace(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if !self.sending() {
            self.paths = paths;
            self.choose_again(cx);
        }
    }

    fn choose_again(&mut self, cx: &mut Context<Self>) {
        self.state = Self::look(cx);
        cx.notify();
    }

    fn send(&mut self, to: Found, pin: Option<String>, cx: &mut Context<Self>) {
        let stop = Arc::new(Stop::default());
        let asked = pin.is_some();
        let events = match send::start(to.clone(), self.paths.clone(), pin, stop.clone()) {
            Ok(events) => events,
            Err(err) => {
                self.state = State::Failed {
                    to,
                    why: format!("Could not start: {err}"),
                };
                return cx.notify();
            }
        };
        self.state = State::Sending {
            to,
            progress: None,
            stop,
        };
        cx.notify();
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            while let Ok(event) = events.recv().await {
                let heard = this.update(cx, |this, cx| this.heard(event, asked, cx));
                if heard.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// `asked` says a PIN went with the offer, so being asked for one means it was wrong.
    fn heard(&mut self, event: Event, asked: bool, cx: &mut Context<Self>) {
        let State::Sending { to, progress, .. } = &mut self.state else {
            return;
        };
        cx.notify();
        let outcome = match event {
            Event::Progress(through) => {
                *progress = Some(through);
                return;
            }
            Event::Done(outcome) => outcome,
        };
        let to = to.clone();
        match outcome {
            Outcome::Sent { took, of } => {
                log(&format!("localsend sent {took} of {of}"));
                self.state = State::Sent { to, took, of };
                self.leave_soon(cx);
            }
            Outcome::Pin => {
                self.state = State::Pin {
                    to,
                    typed: String::new(),
                    wrong: asked,
                };
            }
            Outcome::Failed(why) => {
                log(&format!("localsend failed: {why}"));
                self.state = State::Failed { to, why };
            }
            Outcome::Stopped => {
                log("localsend stopped");
                self.choose_again(cx);
            }
        }
    }

    fn leave_soon(&mut self, cx: &mut Context<Self>) {
        let window = self.window;
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            cx.background_executor().timer(LINGER).await;
            // New files may have come meanwhile.
            let done = this.update(cx, |this, _| matches!(this.state, State::Sent { .. }));
            if done.unwrap_or(false) {
                (window.update(cx, |_, window, _| window.remove_window())).ok();
            }
        })
        .detach();
    }

    fn stop(&self) {
        if let State::Sending { stop, .. } = &self.state {
            stop.stop();
        }
    }

    /// Close the panel; what is being sent stops.
    fn close(&mut self, window: &mut Window) {
        self.stop();
        window.remove_window();
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let command = key.modifiers.control || key.modifiers.alt || key.modifiers.platform;
        match (key.key.as_str(), &mut self.state) {
            ("escape", State::Sending { stop, .. }) => stop.stop(),
            ("escape", State::Pin { .. } | State::Failed { .. }) => self.choose_again(cx),
            ("escape", State::Choosing { .. } | State::Sent { .. }) => return self.close(window),
            ("up", State::Choosing { .. }) => self.at = self.at.saturating_sub(1),
            ("down", State::Choosing { .. }) => {
                self.at = (self.at + 1).min(self.devices.len().saturating_sub(1));
            }
            ("enter", State::Choosing { .. }) => {
                if let Some(to) = self.devices.get(self.at).cloned() {
                    self.send(to, None, cx);
                }
            }
            ("enter", State::Pin { .. }) => self.send_pin(cx),
            ("enter", State::Failed { to, .. }) => {
                let to = to.clone();
                self.send(to, None, cx);
            }
            ("backspace", State::Pin { typed, .. }) => {
                typed.pop();
            }
            (_, State::Pin { typed, .. }) => match key.key_char.as_deref() {
                Some(text) if !command && !text.chars().any(char::is_control) => {
                    typed.push_str(text);
                }
                Some(_) | None => return,
            },
            (_, _) => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn send_pin(&mut self, cx: &mut Context<Self>) {
        if let State::Pin { to, typed, .. } = &self.state
            && !typed.is_empty()
        {
            let (to, typed) = (to.clone(), typed.clone());
            self.send(to, Some(typed), cx);
        }
    }

    /// Keep the window as tall as its content, measured after layout (see `view`).
    fn fit_height(&mut self, wanted: f32, window: &mut Window, cx: &mut Context<Self>) {
        if (wanted - self.height).abs() < 0.5 {
            return;
        }
        self.height = wanted;
        let Some(hwnd) = os::hwnd_of(window) else {
            return;
        };
        fit(hwnd, wanted, window.scale_factor(), cx);
    }
}

/// Make the window at `hwnd` as tall as its content, its bottom where it was, from a foreground
/// task: a resize from `render` or a GPUI callback would re-enter GPUI.
fn fit(hwnd: HWND, wanted: f32, scale: f32, cx: &App) {
    let (w, h) = (
        (WIDTH * scale).round() as i32,
        (wanted * scale).round() as i32,
    );
    let raw = hwnd.0 as usize;
    cx.spawn(async move |_: &mut AsyncApp| {
        let hwnd = HWND(raw as *mut _);
        let Some(r) = os::window_rect(hwnd) else {
            return;
        };
        os::move_window(hwnd, r.left, r.bottom - h, w, h, false);
        os::set_clip(hwnd, rounded(w, h, scale));
    })
    .detach();
}
