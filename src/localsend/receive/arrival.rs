//! The panel that asks before anything comes in, then shows how it goes. It stands where the
//! sending panel does, but comes by itself, so it never takes the focus.

use std::sync::Arc;

use gpui::{
    AnyElement, App, AsyncApp, Bounds, ClickEvent, Context, Global, Render, TitlebarOptions,
    Window, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowOptions, canvas, div,
    point, prelude::*, px, rgb, size,
};

use super::desk::{Answer, Desk, Event, Over};
use crate::icons::{Icon, icon};
use crate::localsend::view::{PAD, badge, bar, glyph, lines, shell};
use crate::localsend::{HEIGHT, LINGER, MARGIN, WIDTH, fit, rounded};
use crate::os::HWND;
use crate::transform::widgets::{button, primary};
use crate::{frame, os};
use model::localsend::Device;

struct Open(WindowHandle<Arrival>);

impl Global for Open {}

enum State {
    Asking,
    /// How far it is, from 0 to 1.
    Coming(f32),
    Over {
        well: bool,
        says: String,
    },
}

struct Arrival {
    from: Device,
    what: String,
    size: u64,
    desk: Arc<Desk>,
    state: State,
    height: f32,
    /// Counts the questions, so an old one's wait to leave doesn't close a new one.
    turn: u32,
}

/// Show what the listener heard.
pub fn hear(event: Event, cx: &mut App) {
    let open = cx.try_global::<Open>().map(|open| open.0);
    match event {
        Event::Asked {
            from,
            what,
            size,
            desk,
        } => {
            let asked = Arrival {
                from,
                what,
                size,
                desk,
                state: State::Asking,
                height: HEIGHT,
                turn: 0,
            };
            ask(asked, open, cx);
        }
        Event::Withdrawn => {
            if let Some(open) = open {
                (open.update(cx, |_, window, _| window.remove_window())).ok();
            }
        }
        Event::Progress(progress) => {
            if let Some(open) = open {
                (open.update(cx, |arrival, _, cx| {
                    arrival.state = State::Coming(progress);
                    cx.notify();
                }))
                .ok();
            }
        }
        Event::Over(over) => {
            if let Some(open) = open {
                (open.update(cx, |arrival, window, cx| {
                    // Whoever cancelled it here knows.
                    if over.stopped && over.came == 0 {
                        window.remove_window();
                    } else {
                        arrival.over(&over, open, cx);
                    }
                }))
                .ok();
            }
        }
    }
}

/// Ask on the panel that is still up from the last one, or a new one.
fn ask(mut asked: Arrival, open: Option<WindowHandle<Arrival>>, cx: &mut App) {
    if let Some(open) = open
        && let Ok((turn, height)) =
            open.update(cx, |arrival, _, _| (arrival.turn + 1, arrival.height))
    {
        (asked.turn, asked.height) = (turn, height);
        (open.update(cx, |arrival, _, cx| {
            *arrival = asked;
            cx.notify();
        }))
        .ok();
        return;
    }
    let desk = asked.desk.clone();
    let Some((_, work, scale)) = os::cursor_monitor() else {
        return desk.answer(Answer::No);
    };
    let physical = |v: f32| (v * scale).round() as i32;
    let logical = |v: i32| px(v as f32 / scale);
    let (w, h) = (physical(WIDTH), physical(HEIGHT));
    let x = work.right - physical(MARGIN) - w;
    let y = work.bottom - physical(MARGIN) - h;
    let at = point(logical(x), logical(y));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            at,
            size(logical(w), logical(h)),
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("Receive files".into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        focus: false,
        show: true,
        kind: os::window_kind(false, at, false),
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        window_min_size: Some(size(px(1.0), px(1.0))),
        ..Default::default()
    };
    let previous = os::foreground_window();
    let opened = cx.open_window(options, move |window, cx| {
        if let Some(hwnd) = os::hwnd_of(window) {
            os::apply_overlay_styles(hwnd);
            let (raw, previous) = (hwnd.0 as usize, previous.0 as usize);
            cx.defer(move |_| {
                let hwnd = HWND(raw as *mut _);
                os::move_window(hwnd, x, y, w, h, true);
                os::set_clip(hwnd, rounded(w, h, scale));
                os::restore_foreground(HWND(previous as *mut _));
            });
        }
        cx.new(|_| asked)
    });
    frame::when_open(cx, opened, move |opened, cx| match opened {
        Ok(handle) => cx.set_global(Open(handle)),
        Err(err) => {
            eprintln!("breve: could not ask about files from LocalSend: {err}");
            desk.answer(Answer::No);
        }
    });
}

impl Arrival {
    fn over(&mut self, over: &Over, window: WindowHandle<Arrival>, cx: &mut Context<Self>) {
        let (came, of) = (over.came, over.of);
        let says = match (&over.why, came) {
            (Some(why), 0) => why.clone(),
            (Some(why), _) => format!("{came} of {of} files are on the ledge. {why}"),
            (None, 1) if of == 1 => "On the ledge, saved in Downloads".into(),
            (None, _) if came == of => format!("{of} files, on the ledge"),
            (None, 0) => "It was cancelled there, or the connection was lost".into(),
            (None, _) => format!("Only {came} of {of} files came. They are on the ledge"),
        };
        let well = came == of && over.why.is_none();
        self.state = State::Over { well, says };
        cx.notify();
        let turn = self.turn;
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            // Bad news takes longer to read.
            let linger = if well { LINGER } else { LINGER * 2 };
            cx.background_executor().timer(linger).await;
            if this
                .update(cx, |this, _| this.turn == turn)
                .unwrap_or(false)
            {
                (window.update(cx, |_, window, _| window.remove_window())).ok();
            }
        })
        .detach();
    }

    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        let column = div().flex().flex_col().gap(px(12.0));
        let about = |says: String| {
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(badge(glyph(&self.from)))
                .child(lines(self.from.name.clone(), says))
        };
        match &self.state {
            State::Asking => {
                let size = model::transform::size(self.size);
                let answer = |answer| {
                    cx.listener(move |arrival: &mut Self, _: &ClickEvent, window, cx| {
                        arrival.desk.answer(answer);
                        match answer {
                            Answer::Yes => arrival.state = State::Coming(0.0),
                            Answer::No | Answer::Withdrawn => window.remove_window(),
                        }
                        cx.notify();
                    })
                };
                column
                    .child(about(format!("Wants to send {}, {size}", self.what)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                button("decline", "Decline")
                                    .px(px(0.0))
                                    .flex_1()
                                    .h(px(36.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .text_sm()
                                    .on_click(answer(Answer::No)),
                            )
                            .child(
                                primary("accept", "Accept", true)
                                    .flex_1()
                                    .on_click(answer(Answer::Yes)),
                            ),
                    )
                    .into_any_element()
            }
            State::Coming(progress) => {
                let stop = button("stop", "Cancel")
                    .on_click(cx.listener(|arrival, _: &ClickEvent, _, _| arrival.desk.stop()));
                let says = format!("Receiving {}, {:.0}%", self.what, progress * 100.0);
                column
                    .child(about(says).child(stop))
                    .child(bar(*progress))
                    .into_any_element()
            }
            State::Over { well: true, says } => about(says.clone())
                .child(icon(Icon::CheckCircle, 22.0, rgb(0x30d158)))
                .into_any_element(),
            State::Over { well: false, says } => column
                .child(about(format!("Sending {}", self.what)))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(0xff453a))
                        .child(says.clone()),
                )
                .into_any_element(),
        }
    }
}

impl Render for Arrival {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        // Measures the laid-out content, so the window can be made exactly as tall.
        let measure = canvas(
            move |bounds, window, _| {
                let height = f32::from(bounds.size.height);
                window.on_next_frame(move |window, cx| {
                    this.update(cx, |arrival, cx| {
                        if (height - arrival.height).abs() >= 0.5
                            && let Some(hwnd) = os::hwnd_of(window)
                        {
                            arrival.height = height;
                            fit(hwnd, height, window.scale_factor(), cx);
                        }
                    })
                    .ok();
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        shell(
            div()
                .relative()
                .p(px(PAD))
                .child(measure)
                .child(self.body(cx)),
        )
    }
}
