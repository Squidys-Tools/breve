//! The progress line of the notch's player and the floating one: the elapsed time, the bar and
//! what is left. Where the app takes a place to play from the bar is a control: it swells under
//! the pointer, follows it while held, and seeks when it is let go (`model::media::Seek`).

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, Div, FontWeight, MouseButton, MouseDownEvent, Pixels, Stateful, canvas, div,
    prelude::*, px, relative, rgba,
};

use super::parts::DIM;
use gpui_glass::controls::pointer;
use model::media::{Progress, Seek, Touch, clock};

/// The line's height, and how far above and below it the bar still takes the pointer.
const HEIGHT: f32 = 12.0;
const REACH: f32 = 6.0;
const TIME_WIDTH: f32 = 48.0;
/// The bar's thickness at rest, and how much it swells.
const BAR: f32 = 8.0;
const SWELL: f32 = 4.0;
/// The filled part's opacity at rest, and how much brighter it is swelled.
const FILL: f32 = 0.6;
const LIT: f32 = 0.35;

type Touched = Rc<dyn Fn(Touch, &mut App)>;

/// Whether the player is moved by dragging it anywhere but its controls, as the floating one is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Under {
    Notch,
    Caption,
}

/// Without a length (a live stream) the bar stays empty and the times blank, so the buttons don't
/// jump. `touched` hears the pointer on a bar that `seeks`; one that doesn't leaves a press to
/// what is under it.
pub(super) fn timeline(
    progress: Option<Progress>,
    seek: &Seek,
    seeks: bool,
    under: Under,
    touched: impl Fn(Touch, &mut App) + 'static,
) -> Div {
    let time = |text: String| {
        div()
            .w(px(TIME_WIDTH))
            .flex_shrink_0()
            .text_size(px(12.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgba(DIM))
            .child(text)
    };
    let (elapsed, left, fraction) = match progress {
        Some(progress) => {
            let shown = seek.shown(progress);
            (
                clock(shown.elapsed),
                format!("−{}", clock(shown.remaining())),
                seek.fraction(progress),
            )
        }
        None => (String::new(), String::new(), 0.0),
    };
    let bar = div()
        .w_full()
        .h(px(BAR + SWELL * seek.swell()))
        .rounded_full()
        .bg(rgba(0xffffff26))
        .child(
            div()
                .h_full()
                .w(relative(fraction))
                .rounded_full()
                .bg(gpui::white().opacity((FILL + LIT * seek.swell()).clamp(0.0, 1.0))),
        );
    let bar = div()
        .id("media-bar")
        .relative()
        .flex_1()
        .h(px(HEIGHT + 2.0 * REACH))
        .flex()
        .items_center()
        .child(bar)
        .when(seeks && progress.is_some(), |bar| {
            // Not in the notch: a pointer on it must still count as over the notch.
            let bar = bar.when(under == Under::Caption, |bar| bar.occlude());
            touchable(bar, seek.is_held(), Rc::new(touched))
        });
    div()
        .h(px(HEIGHT))
        .flex()
        .flex_row()
        .items_center()
        .child(time(elapsed))
        .child(bar)
        .child(time(left).flex().justify_end())
}

/// `bar`, telling `touched` where along it the pointer is.
fn touchable(bar: Stateful<Div>, held: bool, touched: Touched) -> Stateful<Div> {
    let bounds: Rc<Cell<Bounds<Pixels>>> = Rc::default();
    let seen = bounds.clone();
    let along = move |x: Pixels| {
        let bounds = bounds.get();
        f32::from(x - bounds.origin.x) / f32::from(bounds.size.width).max(1.0)
    };
    let (over, pressed, up) = (touched.clone(), touched.clone(), touched.clone());
    let place = along.clone();
    bar.cursor_pointer()
        .child(
            canvas(move |bounds, _, _| seen.set(bounds), |_, (), _, _| {})
                .absolute()
                .size_full(),
        )
        .on_hover(move |hovered, _, cx| over(Touch::Over(*hovered), cx))
        .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, cx| {
            // Not the start of pulling the player out.
            cx.stop_propagation();
            pressed(Touch::Press(place(event.position.x)), cx);
        })
        // A click so quick that no frame came between its press and its end.
        .on_mouse_up(MouseButton::Left, move |_, _, cx| up(Touch::LetGo, cx))
        .when(held, |bar| {
            let dragged = touched.clone();
            bar.child(pointer(
                move |x, _, cx| dragged(Touch::Drag(along(x)), cx),
                move |_, cx| touched(Touch::LetGo, cx),
            ))
        })
}
