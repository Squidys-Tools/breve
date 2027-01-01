//! The launcher's window: a notch of glass of its own, sprung out of the top edge of the
//! monitor under the cursor. Typing searches, arrows choose, Enter opens, Ctrl+K opens the
//! entry's actions. Unlike the island it takes the focus, since it is typed into; it closes
//! when it loses it. There is at most one.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::os::HWND;
use gpui::{
    App, Context, FocusHandle, Global, IntoElement, Render, ScrollHandle, Subscription, Window,
    WindowHandle,
};

use super::actions::Panel;
use super::assign::Assign;
use super::calc::Calc;
use super::emoji::Picker;
use super::files::{FileRow, Finder, Looks};
use super::history::Shelf;
use super::icons::Icons;
use super::snippets::Drawer;
use super::view::{HEIGHT, WIDTH};
use crate::frame::{self, Frame, Popup, Shape, open_window};
use crate::log;
use crate::log::LogErr;
use crate::os;
use model::hotkey::Hotkey;
use model::launcher::Entry;
use model::launcher::bindings::Bindings;
use model::launcher::list::{Prepared, Row, Section};
use model::snippets::Id;
use model::spring::{Spring, SpringConfig};

struct Open(WindowHandle<Palette>);

impl Global for Open {}

/// The launcher's height, springing out of the top edge to its full height.
fn opening() -> Spring {
    let mut height = Spring::new(0.0, SpringConfig::ISLAND);
    height.set_target(HEIGHT);
    height
}

/// What the launcher shows under its notch: the list, or one of its pages in place of it.
pub(super) enum Page {
    List,
    Emoji(Box<Picker>),
    History(Box<Shelf>),
    Snippets(Box<Drawer>),
    Files(Box<Finder>),
}

/// A section header or a row in the flattened list, with rows counted in `rows`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Item {
    Header(Section),
    Row(usize),
}

pub(crate) struct Palette {
    pub(super) focus: FocusHandle,
    pub(super) scroll: ScrollHandle,
    pub(super) frame: Frame,
    pub(super) height: Spring,
    /// The selected row's highlight, sliding to its top in the list.
    pub(super) cursor: Spring,
    last_frame: Option<Instant>,
    /// Folding back into the top edge, to close once it is in.
    pub(super) folding: bool,
    pub(super) entries: Arc<[Entry]>,
    pub(super) prepared: Prepared,
    pub(super) rows: Vec<Row>,
    /// Headers and rows in order, and each one's top in the whole list.
    pub(super) items: Vec<Item>,
    pub(super) tops: Vec<f32>,
    pub(super) selected: usize,
    pub(super) query: String,
    /// The window in front when the launcher opened, which Esc gives the focus back to.
    pub(super) previous: usize,
    hwnd: Option<HWND>,
    pub(super) scale: f32,
    pub(super) icons: Icons,
    /// The files found for the query, listed under the entries.
    pub(super) files: Vec<FileRow>,
    pub(super) looks: Looks,
    /// The actions panel, over the list, while it is open.
    pub(super) panel: Option<Panel>,
    /// The card giving an entry an alias or a shortcut, in the panel's place, while it is open.
    pub(super) assign: Option<Assign>,
    pub(super) bindings: Bindings,
    /// The entries' shortcuts, the ones the user gave them and their own.
    pub(super) shortcuts: BTreeMap<String, Hotkey>,
    pub(super) page: Page,
    /// The calculator and its answer to the query.
    pub(super) calc: Calc,
    /// The apps and commands were read: not for a launcher opened on the emoji page.
    pub(super) loaded: bool,
    pub(super) opened_at: Instant,
    pub(super) logged_first_render: bool,
    _activation: Option<Subscription>,
}

/// Open the launcher on the monitor under the cursor, or fold it if it is open. `previous` is
/// the window that was in front, which gets the focus back on Esc.
pub(crate) fn toggle(cx: &mut App, previous: usize) {
    toggle_page(cx, previous, false);
}

/// As [`toggle`], on the emoji page with `emoji`. Open on the other page, it turns to this one.
pub(crate) fn toggle_page(cx: &mut App, previous: usize, emoji: bool) {
    let open = cx.try_global::<Open>().map(|open| open.0);
    if let Some(handle) = open
        && handle
            .update(cx, |palette, _, cx| palette.answer(emoji, cx))
            .unwrap_or(false)
    {
        return;
    }
    let started = Instant::now();
    let Some((_, work, scale)) = os::cursor_monitor() else {
        return;
    };
    log(&format!("launcher open {work:?}"));
    // Anywhere on the monitor's top edge: the frame hangs it from the middle.
    let origin = ((work.left + work.right) / 2, work.top);
    let opened = open_window(
        cx,
        Popup {
            title: "Breve launcher",
            origin,
            size: (WIDTH, HEIGHT),
            scale,
            activate: true,
            shape: Shape::Hanging,
        },
        move |hwnd, frame, window, cx| {
            if let Some(hwnd) = hwnd {
                os::bring_to_front(hwnd);
                // It hangs where the island does: an island appearing now goes under it.
                frame::keep_on_top(hwnd);
            }
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            let activation = cx.observe_window_activation(
                window,
                |palette: &mut Palette, window: &mut Window, _| {
                    if !window.is_window_active() {
                        palette.close(window);
                    }
                },
            );
            let mut palette = Palette {
                focus,
                scroll: ScrollHandle::new(),
                frame,
                height: opening(),
                cursor: Spring::new(0.0, SpringConfig::ISLAND),
                last_frame: None,
                folding: false,
                entries: Arc::new([]),
                prepared: Prepared::new(&[]),
                rows: Vec::new(),
                items: Vec::new(),
                tops: vec![0.0],
                selected: 0,
                query: String::new(),
                previous,
                hwnd,
                scale,
                icons: Icons::default(),
                files: Vec::new(),
                looks: Looks::default(),
                panel: None,
                assign: None,
                bindings: Bindings::default(),
                shortcuts: BTreeMap::new(),
                page: if emoji {
                    Page::Emoji(Box::new(Picker::new(false)))
                } else {
                    Page::List
                },
                calc: Calc::new(),
                loaded: false,
                opened_at: started,
                logged_first_render: false,
                _activation: Some(activation),
            };
            if !emoji {
                palette.load(cx);
            }
            if cx.has_global::<First>() {
                let First(turn) = cx.remove_global::<First>();
                palette.turn(turn, cx);
            }
            palette
        },
    );
    frame::when_open(cx, opened, |opened, cx| match opened {
        Ok(handle) => cx.set_global(Open(handle)),
        Err(err) => eprintln!("breve: could not open the launcher: {err}"),
    });
}

/// Open the launcher; one already open stays.
pub(crate) fn show(cx: &mut App, previous: usize) {
    let open = cx.try_global::<Open>().map(|open| open.0);
    if open.is_none_or(|handle| handle.update(cx, |_, _, _| ()).is_err()) {
        toggle(cx, previous);
    }
}

/// `update` the launcher, if it is open.
pub(super) fn with_open<T>(
    cx: &mut App,
    update: impl FnOnce(&mut Palette, &mut Context<Palette>) -> T,
) -> Option<T> {
    let handle = cx.try_global::<Open>()?.0;
    // Closed since, it has nothing to update.
    handle.update(cx, |palette, _, cx| update(palette, cx)).ok()
}

/// Close the launcher if it is open, for what a shortcut opens: the window it was opened over.
pub(super) fn dismiss(cx: &mut App) -> Option<usize> {
    let handle = cx.try_global::<Open>()?.0;
    let dismissed = handle.update(cx, |palette, window, _| {
        palette.close(window);
        palette.previous
    });
    dismissed.ok()
}

/// A page the launcher can be opened on.
pub(crate) enum Turn {
    /// The calculator's history.
    History,
    /// The snippets, with a line on what was just done to them.
    Snippets(Option<String>),
    /// The files, searched for this.
    Files(String),
    /// A new snippet's form.
    NewSnippet,
    /// What this snippet asks for, its keyword typed with that delimiter.
    Ask(Id, Option<char>),
}

/// The page the launcher being opened turns to first.
struct First(Turn);

impl Global for First {}

/// Open the launcher on a page; one already open turns to it.
pub(crate) fn turn_to(cx: &mut App, previous: usize, turn: Turn) {
    let open = cx.try_global::<Open>().map(|open| open.0);
    let left = match open {
        Some(handle) => {
            let mut turn = Some(turn);
            let turned = handle.update(cx, |palette, _, cx| {
                if !palette.folding
                    && let Some(turn) = turn.take()
                {
                    palette.turn(turn, cx);
                }
            });
            turned.ok();
            turn
        }
        None => Some(turn),
    };
    if let Some(turn) = left {
        cx.set_global(First(turn));
        toggle(cx, previous);
    }
}

/// Open the launcher on the emoji page; one already open turns to it.
pub(crate) fn show_emoji(cx: &mut App, previous: usize) {
    let open = cx.try_global::<Open>().map(|open| open.0);
    let turned = open.is_some_and(|handle| {
        handle
            .update(cx, |palette, _, cx| match palette.page {
                Page::List => palette.show_emoji(true, cx),
                Page::Emoji(_) => {}
                Page::History(_) | Page::Snippets(_) | Page::Files(_) => {
                    palette.show_emoji(true, cx);
                }
            })
            .is_ok()
    });
    if !turned {
        toggle_page(cx, previous, true);
    }
}

pub(super) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

impl Palette {
    /// A shortcut was pressed while open: the launcher's, or with `emoji` the emoji picker's. On
    /// its page, fold; on the other, turn to it. False if it was already folding.
    fn answer(&mut self, emoji: bool, cx: &mut Context<Self>) -> bool {
        if self.folding {
            return false;
        }
        match (&self.page, emoji) {
            (Page::Emoji(_), true) | (Page::List, false) => return self.fold(cx, true),
            (Page::List, true) => self.show_emoji(true, cx),
            (Page::Emoji(_) | Page::History(_) | Page::Snippets(_) | Page::Files(_), false) => {
                self.leave_page(cx)
            }
            (Page::History(_) | Page::Snippets(_) | Page::Files(_), true) => {
                self.show_emoji(true, cx);
            }
        }
        true
    }

    fn turn(&mut self, turn: Turn, cx: &mut Context<Self>) {
        match turn {
            Turn::History => self.show_history(cx),
            Turn::Snippets(note) => self.show_snippets(note, cx),
            Turn::Files(query) => self.show_files(query, None, cx),
            Turn::NewSnippet => self.new_snippet(cx),
            Turn::Ask(id, delimiter) => self.ask(id, delimiter, false, cx),
        }
    }

    /// Turn back to the list from a page, reading the apps if the launcher opened on the page.
    pub(super) fn leave_page(&mut self, cx: &mut Context<Self>) {
        self.page = Page::List;
        if !self.loaded {
            self.load(cx);
        }
        cx.notify();
    }

    /// Close the launcher at once, leaving the focus where it is: something else took it, or a
    /// command or app is about to.
    pub(super) fn close(&mut self, window: &mut Window) {
        self._activation = None;
        if let Some(hwnd) = self.hwnd {
            frame::release_top(hwnd);
        }
        window.remove_window();
    }

    /// Fold up into the top edge; the window goes once it is folded. `restore` gives the focus
    /// back to the app the launcher came from; opening an app does not, so that app can take it.
    /// False if it was already folding.
    pub(super) fn fold(&mut self, cx: &mut Context<Self>, restore: bool) -> bool {
        if self.folding {
            return false;
        }
        self.folding = true;
        if restore {
            self._activation = None;
            if self.hwnd == Some(os::foreground_window()) {
                os::restore_foreground(HWND(self.previous as *mut _));
            }
        }
        self.height.set_target(0.0);
        cx.notify();
        true
    }

    /// Step the springs for this frame: whether the launcher is still moving.
    pub(super) fn step(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let now = Instant::now();
        let dt =
            (self.last_frame).map_or(1.0 / 120.0, |then| now.duration_since(then).as_secs_f32());
        // Every spring steps: `||` would skip the rest while one moves.
        let page = match &mut self.page {
            Page::List => false,
            Page::Emoji(picker) => picker.step(dt),
            Page::History(_) | Page::Snippets(_) | Page::Files(_) => false,
        };
        let moving = [&mut self.height, &mut self.cursor]
            .map(|spring| spring.step(dt))
            .contains(&true)
            || page;
        self.last_frame = moving.then_some(now);
        // Out of sight, not at rest: the spring swings on unseen for half a second more.
        if self.folding && self.height.value < 1.0 {
            // Not from inside the draw: the window is gone once this update ends.
            cx.spawn_in(window, async move |this, cx| {
                this.update_in(cx, |this, window, _| this.close(window))
                    .log_err();
            })
            .detach();
        } else if moving {
            window.request_animation_frame();
        }
        moving
    }
}

impl Render for Palette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.draw(window, cx)
    }
}
