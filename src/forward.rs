//! Handing events from threads' channels to GPUI views, on the UI thread.

use gpui::{App, Context, Entity};

/// Hand each event from a thread's channel to a view (the island, the stash), on the UI
/// thread, until either side goes away.
pub(crate) fn forward<V: 'static, E: 'static>(
    cx: &mut App,
    view: &Entity<V>,
    events: async_channel::Receiver<E>,
    handle: fn(&mut V, E, &mut Context<V>),
) {
    let view = view.clone();
    cx.spawn(async move |cx| {
        while let Ok(event) = events.recv().await {
            if view.update(cx, |view, cx| handle(view, event, cx)).is_err() {
                break;
            }
        }
    })
    .detach();
}
