//! The notifications card, after Droppy's: what is in Windows' Action Center, newest first, each
//! with its app's icon, title and words. A click opens the app, the × on a hovered one dismisses
//! it, and Clear empties the lot. While the kit is on, one arriving also passes through the
//! notch as a glance, unless Windows itself would hold its banner back (Do not disturb, a
//! full-screen app, the app's banners off). The list comes from `os::notifications`' thread,
//! which waits on the notification database and runs only when it changes; the rules are in
//! `model::notifications`.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, MouseButton, ObjectFit, RenderImage, Task,
    div, img, prelude::*, px, rgba,
};

use super::{Card, Effect, Kit, keep_press};
use crate::icons::{self, Icon};
use crate::os::notifications::{self, Event, Watch};
use crate::sheen;
use crate::{Island, icon, log};
use model::glance::{Glance, Key};
use model::notifications::{Inbox, Notice, ago};

const WIDTH: f32 = 264.0;
const ICON: f32 = 22.0;
const ROW: f32 = 38.0;
const TEXT: u32 = 0xffffffff;
const DIM: u32 = 0xffffff80;
const FAINT: u32 = 0xffffff4d;
const HOVER: u32 = 0xffffff12;

#[derive(Default)]
pub struct State {
    inbox: Inbox,
    icons: HashMap<String, Arc<RenderImage>>,
    /// Windows won't let breve read them.
    denied: bool,
    listening: Option<Listening>,
}

struct Listening {
    _watch: Watch,
    _events: Task<()>,
}

impl State {
    /// Start the watching thread, unless it runs already.
    fn listen(&mut self, cx: &mut Context<Island>) {
        if self.listening.is_some() {
            return;
        }
        let (sender, events) = async_channel::unbounded();
        let Some(watch) = Watch::start(sender) else {
            return;
        };
        let task = cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                let heard = this.update(cx, |island, cx| {
                    island.update_kit(cx, |notes: &mut State, visible, cx| {
                        notes.hear(event, visible, cx)
                    });
                });
                if heard.is_err() {
                    return;
                }
            }
            // The watch gave up (no access, or its thread ended): the next open tries again.
            this.update(cx, |island, cx| {
                island.update_kit(cx, |notes: &mut State, _, _| {
                    notes.listening = None;
                    None
                });
            })
            .ok();
        });
        self.listening = Some(Listening {
            _watch: watch,
            _events: task,
        });
    }

    fn hear(&mut self, event: Event, visible: bool, cx: &mut Context<Island>) -> Option<Effect> {
        let (notices, icons, now) = match event {
            Event::List {
                notices,
                icons,
                now,
            } => (notices, icons, now),
            Event::Denied => {
                self.denied = true;
                if visible {
                    cx.notify();
                }
                return None;
            }
        };
        self.denied = false;
        let gone = (self.icons.iter())
            .filter(|(app, _)| !icons.contains_key(*app))
            .map(|(_, picture)| picture.clone())
            .collect();
        icon::forget(gone, cx);
        self.icons = icons;
        let (arrived, changed) = self.inbox.replace(notices, now);
        if changed && visible {
            cx.notify();
        }
        let newest = arrived.into_iter().next()?;
        let allowed = notifications::banners_allowed(&newest.app_id);
        log(&format!(
            "notification from {}, banner {allowed}",
            newest.app_id
        ));
        if !allowed {
            return None;
        }
        let Notice {
            app_id, app, title, ..
        } = newest;
        Some(Effect::Glance(
            Key::Notification,
            Glance::Notified { app_id, app, title },
        ))
    }

    fn draw(&self, cx: &mut Context<Island>) -> AnyElement {
        let card = div()
            .id("notifications")
            .size_full()
            .py(px(2.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .on_mouse_down(MouseButton::Left, cx.listener(keep_press));
        let list = self.inbox.list();
        let card = card.child(header(list.len(), cx));
        if self.denied {
            return card
                .cursor_pointer()
                .on_click(|_: &ClickEvent, _window, cx| {
                    cx.stop_propagation();
                    notifications::open_settings();
                })
                .child(note("Breve can't read them", Some("Click to allow it")))
                .into_any_element();
        }
        if list.is_empty() {
            return card
                .child(note("No notifications", None))
                .into_any_element();
        }
        let now = notifications::now();
        let rows = list.iter().map(|notice| self.row(notice, now, cx));
        card.child(
            div()
                .id("notices")
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .on_scroll(super::page::keep_wheel)
                .flex()
                .flex_col()
                .children(rows),
        )
        .into_any_element()
    }

    fn row(&self, notice: &Notice, now: i64, cx: &mut Context<Island>) -> AnyElement {
        let id = notice.id;
        let app_id = notice.app_id.clone();
        let picture = match self.icons.get(&notice.app_id) {
            Some(picture) => img(picture.clone())
                .size(px(ICON))
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => div()
                .size(px(ICON))
                .rounded(px(6.0))
                .bg(rgba(0xffffff1f))
                .flex()
                .items_center()
                .justify_center()
                .child(icons::icon(Icon::Bell, 12.0, rgba(DIM)))
                .into_any_element(),
        };
        let dismiss = div()
            .id(("dismiss", id as usize))
            .size(px(16.0))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .hover(|style| style.bg(rgba(0xffffff26)))
            .child(icons::icon(Icon::Close, 9.0, rgba(TEXT)))
            .invisible()
            .group_hover("notice", |style| style.visible())
            .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
            .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                cx.stop_propagation();
                notifications::dismiss(Some(id));
                this.update_kit(cx, |notes: &mut State, _, cx| {
                    if notes.inbox.remove(id) {
                        cx.notify();
                    }
                    None
                });
            }));
        let words = match notice.body.is_empty() {
            true => notice.app.clone(),
            false => notice.body.clone(),
        };
        div()
            .id(("notice", id as usize))
            .group("notice")
            .h(px(ROW))
            .flex_shrink_0()
            .px(px(4.0))
            .rounded(px(sheen::ROW_RADIUS))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .cursor_pointer()
            .hover(|style| style.bg(rgba(HOVER)))
            .on_click(move |_: &ClickEvent, _window, cx| {
                cx.stop_propagation();
                notifications::open_app(app_id.clone());
            })
            .child(picture)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .text_size(px(12.0))
                                    .line_height(px(15.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgba(TEXT))
                                    .child(notice.title.clone()),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(10.0))
                                    .text_color(rgba(FAINT))
                                    .child(ago(notice.at, now)),
                            ),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.0))
                            .line_height(px(14.0))
                            .text_color(rgba(DIM))
                            .child(words),
                    ),
            )
            .child(dismiss)
            .into_any_element()
    }
}

impl Kit for State {
    fn launched(&mut self, cx: &mut Context<Island>) {
        self.listen(cx);
    }

    fn switched_on(&mut self, cx: &mut Context<Island>) {
        self.listen(cx);
    }

    fn shown(&mut self, cx: &mut Context<Island>) {
        self.listen(cx);
    }

    /// The thread stops and the list goes.
    fn switched_off(&mut self, cx: &mut Context<Island>) {
        self.listening = None;
        self.inbox = Inbox::default();
        self.denied = false;
        let pictures = std::mem::take(&mut self.icons).into_values().collect();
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

/// The bell, how many, and Clear while there are any.
fn header(count: usize, cx: &mut Context<Island>) -> Div {
    let label = match count {
        0 => "Notifications".to_string(),
        count => format!("Notifications · {count}"),
    };
    let clear = (count > 0).then(|| {
        div()
            .id("clear-notifications")
            .px(px(6.0))
            .rounded(px(5.0))
            .text_size(px(10.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgba(DIM))
            .cursor_pointer()
            .hover(|style| style.bg(rgba(HOVER)).text_color(rgba(TEXT)))
            .child("Clear")
            .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                cx.stop_propagation();
                notifications::dismiss(None);
                this.update_kit(cx, |notes: &mut State, _, cx| {
                    notes.inbox.clear();
                    cx.notify();
                    None
                });
            }))
    });
    div()
        .h(px(16.0))
        .flex_shrink_0()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .child(icons::icon(Icon::Bell, 11.0, rgba(DIM)).flex_shrink_0())
        .child(
            div()
                .flex_1()
                .text_size(px(10.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgba(DIM))
                .child(label),
        )
        .children(clear)
}

fn note(title: &'static str, detail: Option<&'static str>) -> Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(2.0))
        .child(
            div()
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgba(FAINT))
                .child(title),
        )
        .children(detail.map(|detail| {
            div()
                .text_size(px(11.0))
                .text_color(rgba(FAINT))
                .child(detail)
        }))
}
