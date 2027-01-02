//! The panel that asks before anything comes in, then shows how it goes. It stands where the
//! sending panel does, but comes by itself, so it never takes the focus.

use std::sync::Arc;

use gpui::{
    AnyElement, App, AsyncApp, ClickEvent, Context, Global, Render, Window, WindowHandle, div,
    prelude::*, px, rgb,
};

use super::desk::{Answer, Desk, Event, Over};
use crate::frame;
use crate::frame::corner::{self, Corner, Cornered};
use crate::icons::{Icon, icon};
use crate::localsend::view::{ACROSS, PAD, badge, glyph, lines};
use crate::localsend::{LINGER, stand};
use crate::transform::widgets::{bar, button, primary, problem};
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

/// Who wants to send what.
struct Asked {
    from: Device,
    what: String,
    size: u64,
    desk: Arc<Desk>,
}

struct Arrival {
    asked: Asked,
    state: State,
    /// Counts the questions, so an old one's wait to leave doesn't close a new one.
    turn: u32,
    corner: Corner,
}

impl Cornered for Arrival {
    fn corner(&mut self) -> &mut Corner {
        &mut self.corner
    }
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
            let asked = Asked {
                from,
                what,
                size,
                desk,
            };
            ask(asked, open, cx);
        }
        Event::Withdrawn => {
            if let Some(open) = open {
                (open.update(cx, |arrival, _, cx| arrival.corner.leave(cx))).ok();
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
                (open.update(cx, |arrival, _, cx| {
                    // Whoever cancelled it here knows.
                    if over.stopped && over.came == 0 {
                        arrival.corner.leave(cx);
                    } else {
                        arrival.over(&over, cx);
                    }
                }))
                .ok();
            }
        }
    }
}

/// Ask on the panel that is still up from the last one, or a new one.
fn ask(asked: Asked, open: Option<WindowHandle<Arrival>>, cx: &mut App) {
    let mut asked = Some(asked);
    if let Some(open) = open {
        (open.update(cx, |arrival, _, cx| {
            if !arrival.corner.is_leaving()
                && let Some(asked) = asked.take()
            {
                arrival.asked = asked;
                arrival.state = State::Asking;
                arrival.turn += 1;
                cx.notify();
            }
        }))
        .ok();
    }
    let Some(asked) = asked else {
        return;
    };
    let desk = asked.desk.clone();
    let opened = corner::open(cx, stand("Receive files", false), move |corner, _, _| {
        Arrival {
            asked,
            state: State::Asking,
            turn: 0,
            corner,
        }
    });
    let Some(opened) = opened else {
        return desk.answer(Answer::No);
    };
    frame::when_open(cx, opened, move |opened, cx| match opened {
        Ok(handle) => cx.set_global(Open(handle)),
        Err(err) => {
            eprintln!("breve: could not ask about files from LocalSend: {err}");
            desk.answer(Answer::No);
        }
    });
}

impl Arrival {
    fn over(&mut self, over: &Over, cx: &mut Context<Self>) {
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
            this.update(cx, |this, cx| {
                if this.turn == turn {
                    this.corner.leave(cx);
                }
            })
            .ok();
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
                .child(badge(glyph(&self.asked.from)))
                .child(lines(self.asked.from.name.clone(), says))
        };
        match &self.state {
            State::Asking => {
                let size = model::transform::size(self.asked.size);
                let answer = |answer| {
                    cx.listener(move |arrival: &mut Self, _: &ClickEvent, _, cx| {
                        arrival.asked.desk.answer(answer);
                        match answer {
                            Answer::Yes => arrival.state = State::Coming(0.0),
                            Answer::No | Answer::Withdrawn => arrival.corner.leave(cx),
                        }
                        cx.notify();
                    })
                };
                column
                    .child(about(format!("Wants to send {}, {size}", self.asked.what)))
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
                let stop = button("stop", "Cancel").on_click(
                    cx.listener(|arrival, _: &ClickEvent, _, _| arrival.asked.desk.stop()),
                );
                let says = format!("Receiving {}, {:.0}%", self.asked.what, progress * 100.0);
                column
                    .child(about(says).child(stop))
                    .child(bar(*progress, ACROSS))
                    .into_any_element()
            }
            State::Over { well: true, says } => about(says.clone())
                .child(icon(Icon::CheckCircle, 22.0, rgb(0x30d158)))
                .into_any_element(),
            State::Over { well: false, says } => column
                .child(about(format!("Sending {}", self.asked.what)))
                .child(problem(says.clone()))
                .into_any_element(),
        }
    }
}

impl Render for Arrival {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = div().p(px(PAD)).child(self.body(cx));
        corner::draw(self, content, window, cx)
            .text_color(rgb(0xffffff))
            .text_sm()
    }
}
