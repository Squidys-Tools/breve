//! The tray icon's menu, laid out like Droppy's menu-bar menu, in the notch's glass: a header
//! with the version, the ledge, stash and clipboard, the kits' lines, then Settings, the update
//! and Quit. Unlike the notch it takes the focus while it is up, as a menu does, for the arrows,
//! Enter, Escape and the access keys; it closes when it loses it.
//! Every choice goes to the island as the [`TrayEvent`] the old Win32 menu sent. What it lists
//! is in `lines`.

use std::sync::Arc;

use crate::os::HWND;
use gpui::{
    AnyWindowHandle, App, Context, FocusHandle, Global, KeyDownEvent, RenderImage, Subscription,
    Window, WindowHandle,
};

use super::TrayEvent;
use super::lines::{HEADER_ICON, Item, Line, WIDTH, height, lines};
use crate::frame::{Frame, Popup, Shape, open_window, when_open};
use crate::kits::MenuItem;
use crate::{app_icon, clipboard, log, os};
use model::menu;

/// What the menu shows, read once as it opens.
#[derive(Clone)]
pub(super) struct Counts {
    pub ledge: usize,
    pub stash: usize,
    pub clipboard: bool,
    /// Whether the floating player is out; none without Now Playing.
    pub player: Option<bool>,
    /// The launcher's shortcut while its kit is on; none while it is off.
    pub launcher: Option<String>,
}

/// What foreground does as the menu closes.
#[derive(Clone, Copy)]
enum Hand {
    /// Back to the window that had it, for a choice that opens nothing.
    Back,
    /// Kept by breve, for a window of its own that is about to come to the front.
    Keep,
    /// Left alone: the user clicked somewhere else.
    Leave,
}

struct Open(WindowHandle<Menu>);

impl Global for Open {}

pub struct Menu {
    pub(super) lines: Vec<Line>,
    /// The kits' lines, each with its kit's place in the catalog.
    pub(super) kits: Vec<(usize, MenuItem)>,
    pub(super) counts: Counts,
    pub(super) icon: Option<Arc<RenderImage>>,
    /// The line under the pointer or the arrows.
    pub(super) highlight: Option<usize>,
    pub(super) frame: Frame,
    pub(super) focus: FocusHandle,
    hwnd: Option<HWND>,
    handle: Option<AnyWindowHandle>,
    /// The window in front before the menu, which gets the foreground back.
    previous: usize,
    closed: bool,
    _activation: Option<Subscription>,
}

/// Open the menu at `at` (physical screen pixels), in place of one already up, with the lines the
/// kits that are on add.
pub(crate) fn open(
    cx: &mut App,
    at: (i32, i32),
    previous: usize,
    kits: Vec<(usize, MenuItem)>,
    launcher_on: bool,
) {
    if let Some(handle) = cx.try_global::<Open>().map(|open| open.0) {
        handle
            .update(cx, |menu, _, cx| menu.close(Hand::Leave, cx))
            .ok();
    }
    let Some((work, scale)) = os::monitor_at(at) else {
        return;
    };
    let counts = Counts {
        ledge: super::ledge_count(),
        stash: super::stash_count(),
        clipboard: clipboard::is_enabled(),
        player: super::player(),
        launcher: launcher_on.then(|| crate::launcher::SHORTCUT.get().to_string()),
    };
    let icon = app_icon::render_image((HEADER_ICON * scale).ceil() as u32);
    let lines = lines(
        counts.ledge > 0,
        counts.stash > 0,
        counts.player,
        kits.len(),
        counts.launcher.is_some(),
    );
    let size_px = (WIDTH, height(&lines));
    let to_px = |v: f32| (v * scale).round() as i32;
    let origin = menu::place(at, (to_px(size_px.0), to_px(size_px.1)), work);
    log(&format!("menu at {origin:?}"));
    let opened = open_window(
        cx,
        Popup {
            title: "Breve menu",
            origin,
            size: size_px,
            scale,
            activate: true,
            shape: Shape::Floating,
        },
        move |hwnd, frame, window, cx| {
            if let Some(hwnd) = hwnd {
                os::bring_to_front(hwnd);
            }
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            let activation = cx.observe_window_activation(window, |menu: &mut Menu, window, cx| {
                if !window.is_window_active() {
                    menu.deactivated(cx);
                }
            });
            Menu {
                lines,
                kits,
                counts,
                icon,
                highlight: None,
                frame,
                focus,
                hwnd,
                handle: None,
                previous,
                closed: false,
                _activation: Some(activation),
            }
        },
    );
    when_open(cx, opened, move |opened, cx| match opened {
        Ok(handle) => {
            handle
                .update(cx, |menu, _, _| menu.handle = Some(handle.into()))
                .ok();
            cx.set_global(Open(handle));
        }
        Err(err) => {
            eprintln!("breve: could not open the menu: {err}");
            os::restore_foreground(HWND(previous as *mut _));
        }
    });
}

impl Menu {
    pub(super) fn item(&self, at: usize) -> Option<Item> {
        match self.lines.get(at)? {
            Line::Item(item) => Some(*item),
            Line::Header | Line::Gap => None,
        }
    }

    /// Its label, with `&` before its access key.
    pub(super) fn label(&self, item: Item) -> &'static str {
        match item {
            Item::Kit(at) => self.kits.get(at).map_or("", |(_, line)| line.label),
            Item::Show
            | Item::Stash
            | Item::Player(_)
            | Item::Clipboard
            | Item::Launcher
            | Item::Lock
            | Item::Settings
            | Item::CheckUpdates
            | Item::Update(_)
            | Item::Quit => item.label(),
        }
    }

    pub(super) fn enabled(&self, item: Item) -> bool {
        match item {
            Item::Clipboard => self.counts.clipboard,
            Item::Launcher => self.counts.launcher.is_some(),
            Item::Show
            | Item::Stash
            | Item::Player(_)
            | Item::Lock
            | Item::Settings
            | Item::Kit(_)
            | Item::CheckUpdates
            | Item::Update(_)
            | Item::Quit => true,
        }
    }

    /// Losing the focus closes it, unless it is back by the time that has settled.
    fn deactivated(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            this.update(cx, |menu, cx| {
                let front = os::foreground_window();
                if menu.hwnd != Some(front) {
                    menu.close(Hand::Leave, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn close(&mut self, hand: Hand, cx: &mut Context<Self>) {
        if self.closed {
            return;
        }
        self.closed = true;
        self._activation = None;
        match hand {
            Hand::Back => os::restore_foreground(HWND(self.previous as *mut _)),
            Hand::Keep => super::hold_foreground(),
            Hand::Leave => {}
        }
        if let Some(handle) = self.handle.take() {
            cx.defer(move |cx| {
                handle
                    .update(cx, |_, window, _| window.remove_window())
                    .ok();
            });
        }
    }

    pub(super) fn hover(&mut self, at: usize, hovered: bool, cx: &mut Context<Self>) {
        if !self.item(at).is_some_and(|item| self.enabled(item)) {
            return;
        }
        if hovered {
            self.highlight = Some(at);
        } else if self.highlight == Some(at) {
            self.highlight = None;
        }
        cx.notify();
    }

    fn highlight_item(&self) -> Option<Item> {
        self.highlight.and_then(|at| self.item(at))
    }

    pub(super) fn choose(&mut self, item: Item, cx: &mut Context<Self>) {
        if !self.enabled(item) {
            return;
        }
        let previous = self.previous;
        let (hand, event) = match item {
            Item::Show => (Hand::Back, TrayEvent::Show),
            Item::Stash => (Hand::Back, TrayEvent::ShowStash),
            Item::Player(_) => (Hand::Back, TrayEvent::Player),
            Item::Clipboard => (Hand::Keep, TrayEvent::Clipboard(previous)),
            Item::Launcher => (Hand::Keep, TrayEvent::Launcher(previous)),
            Item::Lock => (Hand::Back, TrayEvent::Lock),
            Item::Settings => (Hand::Back, TrayEvent::OpenSettings),
            Item::Kit(at) => {
                let Some((kit, line)) = self.kits.get(at) else {
                    return;
                };
                (Hand::Back, TrayEvent::Kit(*kit, line.action))
            }
            Item::CheckUpdates => (Hand::Back, TrayEvent::CheckUpdates),
            Item::Update(_) => (Hand::Back, TrayEvent::Update),
            Item::Quit => (Hand::Back, TrayEvent::Quit),
        };
        self.close(hand, cx);
        super::send(event);
    }

    pub(super) fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        match key.key.as_str() {
            "escape" => return self.close(Hand::Back, cx),
            "down" | "up" => {
                let choosable: Vec<bool> = (0..self.lines.len())
                    .map(|at| self.item(at).is_some_and(|item| self.enabled(item)))
                    .collect();
                self.highlight = menu::step(&choosable, self.highlight, key.key == "down");
            }
            "enter" | "space" => {
                if let Some(item) = self.highlight_item() {
                    return self.choose(item, cx);
                }
            }
            _ => {
                let Some(typed) = key.key_char.as_deref().and_then(|t| t.chars().next()) else {
                    return;
                };
                let items: Vec<Item> = (0..self.lines.len())
                    .filter_map(|at| self.item(at))
                    .collect();
                let labels = items.iter().map(|item| self.label(*item));
                if let Some(at) = menu::by_access_key(labels, typed) {
                    return self.choose(items[at], cx);
                }
                return;
            }
        }
        cx.stop_propagation();
        cx.notify();
    }
}
