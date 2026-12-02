//! The palette's small motions: things fade and lift into place as they first appear, each a
//! one-shot GPUI animation that asks for frames only until it ends.

use std::time::Duration;

use gpui::{Animation, AnimationExt, ElementId, IntoElement, Styled, px};

/// How long an element takes to settle once it starts.
const ENTER: Duration = Duration::from_millis(220);

/// Fade `element` in and lift it `rise` pixels into place, starting `delay` after it is first
/// drawn. A new `id` plays it again. It sets `top`, so not for an absolutely placed element.
pub fn enter<E: Styled + IntoElement + 'static>(
    element: E,
    id: impl Into<ElementId>,
    delay: Duration,
    rise: f32,
) -> impl IntoElement {
    let (animation, shown) = after(delay);
    element.with_animation(id, animation, move |element, t| {
        let shown = shown(t);
        element.top(px(rise * (1.0 - shown))).opacity(shown)
    })
}

/// Fade `element` in, starting `delay` after it is first drawn.
pub fn fade_in<E: Styled + IntoElement + 'static>(
    element: E,
    id: impl Into<ElementId>,
    delay: Duration,
) -> impl IntoElement {
    let (animation, shown) = after(delay);
    element.with_animation(id, animation, move |element, t| element.opacity(shown(t)))
}

/// One animation spanning `delay` and the entrance, and how far in the entrance is at each
/// point of it.
fn after(delay: Duration) -> (Animation, impl Fn(f32) -> f32) {
    let total = delay + ENTER;
    let wait = delay.as_secs_f32() / total.as_secs_f32();
    let shown = move |t: f32| ease_out(((t - wait) / (1.0 - wait)).clamp(0.0, 1.0));
    (Animation::new(total), shown)
}

/// Cubic ease-out: quick to start, soft to land.
pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}
