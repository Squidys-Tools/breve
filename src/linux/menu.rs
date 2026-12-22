//! The menu a chip, the stash and Transform's fields open at the pointer. Linux has no menu to
//! call for one, so it is breve's own, in the tray menu's look: a popup that takes the keyboard while
//! it is up, and closes at a click elsewhere.

use std::sync::OnceLock;

use async_channel::{Sender, bounded, unbounded};
use gpui::{
    AnyElement, App, Context, FocusHandle, KeyDownEvent, Subscription, TextRun, Window,
    WindowTextSystem, div, font, prelude::*, px, rgb, rgba,
};
use model::menu::{by_access_key, place, shown, step};

use super::HWND;
use crate::frame::{Frame, Popup, Shape, open_window, when_open};
use crate::icons::Icon;
use crate::log::LogErr;
use crate::os;
use crate::tray::lines::{GAP, PAD, ROW};
use crate::tray::menu_view::{BESIDE, LABEL, TEXT, gap, glyph, row};

#[derive(Clone, Copy)]
pub enum Entry {
    /// A command and its label (`&` marks the access key). Ids start at 1.
    Item(usize, &'static str),
    /// One of a set of choices: checked when it is the current one, greyed when unavailable.
    Choice {
        id: usize,
        label: &'static str,
        checked: bool,
        enabled: bool,
    },
    Separator,
}

impl Entry {
    fn label(&self) -> &'static str {
        match self {
            Entry::Item(_, label) | Entry::Choice { label, .. } => label,
            Entry::Separator => "",
        }
    }

    /// What choosing it gives, if it can be chosen.
    fn id(&self) -> Option<usize> {
        match self {
            Entry::Item(id, _) => Some(*id),
            Entry::Choice { id, enabled, .. } => enabled.then_some(*id),
            Entry::Separator => None,
        }
    }

    fn height(&self) -> f32 {
        match self {
            Entry::Item(..) | Entry::Choice { .. } => ROW,
            Entry::Separator => GAP,
        }
    }
}

struct Request {
    entries: Vec<Entry>,
    /// Closed without an answer when the menu goes.
    answer: Sender<usize>,
}

static REQUESTS: OnceLock<Sender<Request>> = OnceLock::new();

/// Show `entries` at the pointer and wait for a choice: its id, or `None` if dismissed. The menu
/// is a window on the UI thread, so never call it there.
pub fn popup(entries: &[Entry]) -> Option<usize> {
    let (answer, chosen) = bounded(1);
    let request = Request {
        entries: entries.to_vec(),
        answer,
    };
    REQUESTS.get()?.send_blocking(request).log_err()?;
    chosen.recv_blocking().ok()
}

/// Open the menus [`popup`] asks for.
pub(super) fn listen(cx: &App) {
    let (requests, asked) = unbounded();
    if REQUESTS.set(requests).is_err() {
        return;
    }
    cx.spawn(async move |cx| {
        while let Ok(request) = asked.recv().await {
            cx.update(|cx| open(request, cx));
        }
    })
    .detach();
}

struct Menu {
    entries: Vec<Entry>,
    answer: Sender<usize>,
    size: (f32, f32),
    /// The line under the pointer or the arrows.
    highlight: Option<usize>,
    frame: Frame,
    focus: FocusHandle,
    hwnd: Option<HWND>,
    /// The window in front before the menu, which gets the keyboard back.
    previous: HWND,
    _activation: Subscription,
}

fn width(entries: &[Entry], cx: &App) -> f32 {
    let system = WindowTextSystem::new(cx.text_system().clone());
    let widest = entries.iter().map(|entry| {
        let text = shown(entry.label());
        let run = TextRun {
            len: text.len(),
            font: font(".SystemUIFont"),
            color: rgba(TEXT).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = system.layout_line(&text, px(LABEL), &[run], None);
        f32::from(line.width)
    });
    (widest.fold(0.0, f32::max) + BESIDE + 2.0 * PAD).ceil()
}

fn open(request: Request, cx: &mut App) {
    let Some((at, work, scale)) = os::cursor_monitor() else {
        return;
    };
    let Request { entries, answer } = request;
    let tall = PAD * 2.0 + entries.iter().map(Entry::height).sum::<f32>();
    let size = (width(&entries, cx), tall);
    let previous = os::foreground_window();
    let to_px = |v: f32| (v * scale).round() as i32;
    let popup = Popup {
        title: "Breve menu",
        origin: place(at, (to_px(size.0), to_px(size.1)), work),
        size,
        scale,
        activate: true,
        shape: Shape::Floating,
    };
    let opened = open_window(cx, popup, move |hwnd, frame, window, cx| {
        if let Some(hwnd) = hwnd {
            os::bring_to_front(hwnd);
        }
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let activation = cx.observe_window_activation(window, |menu: &mut Menu, window, cx| {
            if !window.is_window_active() {
                menu.deactivated(window, cx);
            }
        });
        Menu {
            entries,
            answer,
            size,
            highlight: None,
            frame,
            focus,
            hwnd,
            previous,
            _activation: activation,
        }
    });
    when_open(cx, opened, |opened, _| {
        opened.log_err();
    });
}

impl Menu {
    /// Losing the focus closes it, unless it is back by the time that has settled.
    fn deactivated(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            this.update_in(cx, |menu, window, _| {
                if menu.hwnd != Some(os::foreground_window()) {
                    window.remove_window();
                }
            })
            .ok();
        })
        .detach();
    }

    fn close(&self, window: &mut Window) {
        os::restore_foreground(self.previous);
        window.remove_window();
    }

    fn choose(&mut self, at: usize, window: &mut Window) {
        if let Some(id) = self.entries.get(at).and_then(Entry::id) {
            self.close(window);
            self.answer.try_send(id).log_err();
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        match key.key.as_str() {
            "escape" => return self.close(window),
            "down" | "up" => {
                let choosable: Vec<bool> =
                    (self.entries.iter().map(|entry| entry.id().is_some())).collect();
                self.highlight = step(&choosable, self.highlight, key.key == "down");
            }
            "enter" | "space" => {
                if let Some(at) = self.highlight {
                    return self.choose(at, window);
                }
            }
            _ => {
                let typed = key.key_char.as_deref().and_then(|text| text.chars().next());
                let labels = self.entries.iter().map(Entry::label);
                if let Some(at) = typed.and_then(|typed| by_access_key(labels, typed)) {
                    return self.choose(at, window);
                }
                return;
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn line(&self, at: usize, entry: Entry, cx: &mut Context<Self>) -> AnyElement {
        let checked = match entry {
            Entry::Separator => return gap().into_any_element(),
            Entry::Item(..) => false,
            Entry::Choice { checked, .. } => checked,
        };
        let enabled = entry.id().is_some();
        let lit = enabled && self.highlight == Some(at);
        let check = checked.then(|| glyph(Icon::CheckCircle, rgb(0xffffff)));
        let name = format!("item-{at}").into();
        row(name, lit, enabled, check, entry.label(), None)
            .on_hover(cx.listener(move |menu, hovered: &bool, _, cx| {
                if *hovered {
                    menu.highlight = Some(at);
                } else if menu.highlight == Some(at) {
                    menu.highlight = None;
                }
                cx.notify();
            }))
            .on_click(cx.listener(move |menu, _, window, _| menu.choose(at, window)))
            .into_any_element()
    }
}

impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (wide, tall) = self.size;
        (self.frame).sync(wide, tall, 0.0, window.scale_factor(), false, cx);
        let viewport = window.viewport_size();
        let lines: Vec<AnyElement> = (self.entries.clone().into_iter().enumerate())
            .map(|(at, entry)| self.line(at, entry, cx))
            .collect();
        let content = div()
            .size_full()
            .flex()
            .flex_col()
            .p(px(PAD))
            .children(lines)
            .into_any_element();
        div()
            .id("menu")
            .relative()
            .w(viewport.width)
            .h(viewport.height)
            .text_color(rgba(TEXT))
            .text_size(px(LABEL))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Menu::on_key))
            .children(self.frame.draw(viewport, tall, content, None))
    }
}
