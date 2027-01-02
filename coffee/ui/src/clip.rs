//! The part of a clip to keep: its frames in a strip, with a yellow frame round the part, pulled by either end.

use breve_core::transform::{Act as On, End, PAD, STRIP, TIMES, Transform, WIDTH, moment};
use coffee::*;
use model::transform::Action;

use crate::pictures::Pictures;
use crate::style::*;
use crate::transform::{SOFT, TransformView};

pub const TALL: f32 = STRIP + TIMES;
const WIDE: f32 = WIDTH - 4.0 * PAD;
const YELLOW: Color = rgb(0xffd60a);
/// How wide an end is to pull.
const GRIP: f32 = 12.0;

pub fn range(transform: &Transform, frames: &Pictures<usize>) -> Node {
    let Some(clip) = transform
        .action
        .and_then(|action| transform.clip_of(action))
    else {
        return row()
            .h(TALL)
            .items_center()
            .justify_center()
            .child(text("Looking at the clip…").size(BODY).color(SOFT));
    };
    let (from, to) = transform.options.range;
    let room = WIDE - 2.0 * GRIP;
    let count = clip.frames.len().max(1);
    let each = WIDE / count as f32;
    let strip = (0..count).filter_map(|at| {
        let pixels = frames.of(&at)?;
        Some(
            image(pixels)
                .absolute()
                .left(at as f32 * each)
                .w(each)
                .h(STRIP),
        )
    });
    let (left, right) = (room * from, room * to + 2.0 * GRIP);
    let shade = |x: f32, wide: f32| {
        stack()
            .absolute()
            .left(x)
            .top(0)
            .w(wide.max(0.0))
            .h(STRIP)
            .bg(rgba(0x000000a6))
    };
    let grip = |x: f32| {
        row()
            .absolute()
            .left(x)
            .top(0)
            .w(GRIP)
            .h(STRIP)
            .items_center()
            .justify_center()
            .bg(YELLOW)
            .child(stack().w(2).h(14).rounded_full().bg(rgba(0x00000099)))
    };
    let edge = |y: f32| {
        stack()
            .absolute()
            .left(left)
            .top(y)
            .w(right - left)
            .h(2)
            .bg(YELLOW)
    };
    let picture = stack()
        .key("clip")
        .w(WIDE)
        .h(STRIP)
        .rounded(8)
        .clip()
        .bg(FACE)
        .cursor(Cursor::ResizeX)
        .children(strip)
        .child(shade(0.0, left))
        .child(shade(right, WIDE - right))
        .child(edge(0.0))
        .child(edge(STRIP - 2.0))
        .child(grip(left))
        .child(grip(right - GRIP))
        .on_drag(move |this: &mut TransformView, e, cx| {
            let at = (e.pos.x - GRIP) / room;
            // The press takes the nearer end, and has it until it is let go.
            let end = match this.pulled {
                Some(end) => end,
                None if at < (from + to) / 2.0 => End::Start,
                None => End::Finish,
            };
            this.pulled = (e.phase != Phase::Ended).then_some(end);
            this.act(On::Range(end, at), cx);
        });
    let time = |seconds: f32| {
        text(moment(seconds))
            .size(11)
            .font(Font::TABULAR)
            .color(SOFT)
    };
    let seconds = transform.options.seconds(clip.seconds);
    let kept = match transform.action == Some(Action::MakeGif) && !transform.button().1 {
        true => format!("{}, and a GIF is at most 30 s", moment(seconds)),
        false => format!("{} kept", moment(seconds)),
    };
    col().child(picture).child(
        row()
            .h(TIMES)
            .items_center()
            .justify_between()
            .child(time(from * clip.seconds))
            .child(text(kept).size(11).font(Font::TABULAR).color(SOFT))
            .child(time(to * clip.seconds)),
    )
}
