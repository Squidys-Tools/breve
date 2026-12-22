//! What Copy text puts over a display: the screen as it was when it was asked for, dimmed but for
//! what the drag has over it. Letting go picks that; Esc or the right button gives up.

use std::sync::Arc;

use gpui::{
    Context, CursorStyle, Div, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels, Point, Render, RenderImage, Window, div, img,
    prelude::*, px, rgba,
};

use crate::icons::{self, Icon};
use model::screen_text::{Area, picked};

const DIM: u32 = 0x00000066;
const WHITE: u32 = 0xffffffe6;

/// What a view tells the kit.
pub(super) enum Said {
    Picked {
        picture: Arc<RenderImage>,
        area: Area,
    },
    GivenUp,
}

pub(super) struct View {
    picture: Arc<RenderImage>,
    /// The drag's corners: where it began, and where it is or ended.
    drag: Option<(Point<Pixels>, Point<Pixels>)>,
    /// The drag is over, and the text under it is being read.
    reading: bool,
    say: async_channel::Sender<Said>,
    focus: FocusHandle,
}

impl View {
    pub(super) fn new(
        picture: Arc<RenderImage>,
        say: async_channel::Sender<Said>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        View {
            picture,
            drag: None,
            reading: false,
            say,
            focus,
        }
    }

    fn pressed(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.reading {
            self.drag = Some((event.position, event.position));
            cx.notify();
        }
    }

    fn moved(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.reading
            && event.dragging()
            && let Some((_, to)) = &mut self.drag
        {
            *to = event.position;
            cx.notify();
        }
    }

    fn released(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.reading {
            return;
        }
        let Some((from, _)) = self.drag.take() else {
            return;
        };
        cx.notify();
        let corner = |at: Point<Pixels>| (f32::from(at.x), f32::from(at.y));
        let over = window.viewport_size();
        let size = self.picture.size(0).map(|side| side.0.unsigned_abs());
        let area = picked(
            corner(from),
            corner(event.position),
            (f32::from(over.width), f32::from(over.height)),
            (size.width, size.height),
        );
        if let Some(area) = area {
            self.drag = Some((from, event.position));
            self.reading = true;
            let picture = Arc::clone(&self.picture);
            self.tell(Said::Picked { picture, area }, window);
        }
    }

    fn give_up(&mut self, window: &mut Window) {
        self.tell(Said::GivenUp, window);
    }

    /// Tell the kit, which closes the windows; with nobody there to, this one closes itself.
    fn tell(&self, said: Said, window: &mut Window) {
        if self.say.try_send(said).is_err() {
            window.remove_window();
        }
    }

    /// The dimmed screen, clear inside the drag.
    fn shade(&self, window: &Window) -> Div {
        let whole = div().absolute().inset_0();
        let Some((from, to)) = self.drag else {
            return whole.bg(rgba(DIM));
        };
        let over = window.viewport_size();
        let (left, right) = (
            from.x.min(to.x).max(px(0.0)),
            from.x.max(to.x).min(over.width),
        );
        let (top, bottom) = (
            from.y.min(to.y).max(px(0.0)),
            from.y.max(to.y).min(over.height),
        );
        let dim = || div().absolute().bg(rgba(DIM));
        whole
            .child(dim().top_0().left_0().w_full().h(top))
            .child(dim().top(bottom).left_0().w_full().bottom_0())
            .child(dim().top(top).left_0().w(left).h(bottom - top))
            .child(dim().top(top).left(right).right_0().h(bottom - top))
            .child(
                div()
                    .absolute()
                    .left(left)
                    .top(top)
                    .w(right - left)
                    .h(bottom - top)
                    .border_1()
                    .border_color(rgba(WHITE)),
            )
    }

    /// What to do, or what is being done: gone during a drag, which may want what is under it.
    fn hint(&self) -> Option<Div> {
        let line = match (self.reading, self.drag) {
            (true, _) => "Reading the text…",
            (false, None) => "Drag over text to copy it, or press Esc",
            (false, Some(_)) => return None,
        };
        let pill = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(14.0))
            .h(px(34.0))
            .rounded_full()
            .bg(rgba(0x000000d9))
            .border_1()
            .border_color(rgba(0xffffff1f))
            .text_size(px(13.0))
            .text_color(rgba(WHITE))
            .child(icons::icon(Icon::CopyText, 16.0, rgba(WHITE)))
            .child(line);
        let row = div().absolute().top(px(24.0)).left_0().w_full();
        Some(row.flex().justify_center().child(pill))
    }
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("copy-text")
            .size_full()
            .relative()
            .cursor(CursorStyle::Crosshair)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, _| {
                if event.keystroke.key == "escape" {
                    view.give_up(window);
                }
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::pressed))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|view, _: &MouseDownEvent, window, _| view.give_up(window)),
            )
            .on_mouse_move(cx.listener(Self::moved))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::released))
            .child(
                img(self.picture.clone())
                    .size_full()
                    .object_fit(ObjectFit::Fill),
            )
            .child(self.shade(window))
            .children(self.hint())
    }
}
