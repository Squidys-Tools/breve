//! The launcher's window: a notch of glass of its own, sprung out of the top edge of the
//! monitor under the cursor. Typing searches, arrows choose, Enter opens, Ctrl+K opens the
//! entry's actions. Unlike the island it takes the focus, since it is typed into; it closes
//! when it loses it. There is at most one.

use std::ops::Range;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::os::HWND;
use gpui::{
    App, Context, FocusHandle, Global, IntoElement, Render, ScrollHandle, Subscription, Window,
    WindowHandle, point, px,
};

use super::actions::Panel;
use super::emoji::Picker;
use super::icons::Icons;
use super::view::{HEIGHT, ICON, LIST, ROW, WIDTH};
use super::{commands, index, store};
use crate::frame::{self, Frame, Popup, Shape, open_window};
use crate::log;
use crate::log::LogErr;
use crate::os;
use model::launcher::list::{Prepared, Row, Section};
use model::launcher::{Entry, Kind};
use model::spring::{Spring, SpringConfig};

struct Open(WindowHandle<Palette>);

impl Global for Open {}

/// The launcher's height, springing out of the top edge to its full height.
fn opening() -> Spring {
    let mut height = Spring::new(0.0, SpringConfig::ISLAND);
    height.set_target(HEIGHT);
    height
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
    prepared: Prepared,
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
    /// The actions panel, over the list, while it is open.
    pub(super) panel: Option<Panel>,
    /// The emoji page, in place of the list while it shows.
    pub(super) emoji: Option<Picker>,
    /// The apps and commands were read: not for a launcher opened on the emoji page.
    loaded: bool,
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
                panel: None,
                emoji: emoji.then(|| Picker::new(false)),
                loaded: false,
                opened_at: started,
                logged_first_render: false,
                _activation: Some(activation),
            };
            if !emoji {
                palette.load(cx);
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

/// Open the launcher on the emoji page; one already open turns to it.
pub(crate) fn show_emoji(cx: &mut App, previous: usize) {
    let open = cx.try_global::<Open>().map(|open| open.0);
    let turned = open.is_some_and(|handle| {
        handle
            .update(cx, |palette, _, cx| {
                if palette.emoji.is_none() {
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

fn item_height(item: Item) -> f32 {
    match item {
        Item::Header(_) => super::view::HEADER,
        Item::Row(_) => ROW,
    }
}

impl Palette {
    /// A shortcut was pressed while open: the launcher's, or with `emoji` the emoji picker's. On
    /// its page, fold; on the other, turn to it. False if it was already folding.
    fn answer(&mut self, emoji: bool, cx: &mut Context<Self>) -> bool {
        if self.folding {
            return false;
        }
        match (self.emoji.is_some(), emoji) {
            (true, true) | (false, false) => return self.fold(cx, true),
            (false, true) => self.show_emoji(true, cx),
            (true, false) => self.leave_emoji(cx),
        }
        true
    }

    /// Turn back to the list from the emoji page, reading the apps if it opened there.
    pub(super) fn leave_emoji(&mut self, cx: &mut Context<Self>) {
        self.emoji = None;
        if !self.loaded {
            self.load(cx);
        }
        cx.notify();
    }

    /// Read the cached index now, list it, and refresh it once on a worker thread.
    fn load(&mut self, cx: &mut Context<Self>) {
        self.loaded = true;
        index::load();
        self.reload_index(cx);
        let refresh = index::refresh();
        cx.spawn(async move |this, cx| {
            if refresh.recv().await.is_ok() {
                this.update(cx, |this, cx| this.reload_index(cx)).log_err();
            }
        })
        .detach();
    }

    /// The index or the commands changed; keep the selected entry where it still exists.
    fn reload_index(&mut self, cx: &mut Context<Self>) {
        let held = self.entry(self.selected).map(|entry| entry.id.clone());
        let apps = index::current();
        let commands = commands::entries();
        let mut entries = Vec::with_capacity(apps.len() + commands.len());
        entries.extend(apps.iter().cloned());
        entries.extend(commands);
        self.entries = Arc::from(entries);
        self.prepared = Prepared::new(&self.entries);
        self.refilter_holding(cx, held, true);
    }

    /// Filter the prepared entries into rows, then flatten the rows and their section headers.
    pub(super) fn refilter(&mut self, cx: &mut Context<Self>, preserve: bool) {
        let held = preserve
            .then(|| self.entry(self.selected).map(|entry| entry.id.clone()))
            .flatten();
        self.refilter_holding(cx, held, preserve);
    }

    fn refilter_holding(&mut self, cx: &mut Context<Self>, held: Option<String>, preserve: bool) {
        self.rows = self.prepared.listed(
            &self.query,
            &store::favorites(),
            &store::frecency(),
            now(),
            usize::MAX,
        );
        // Its entry removed from the index, the actions panel has nothing to act on.
        if let Some(panel) = &self.panel
            && self.position(&panel.id).is_none()
        {
            self.panel = None;
        }
        self.rebuild_items();
        if !preserve {
            self.scroll.set_offset(point(px(0.0), px(0.0)));
        }
        let at = held
            .and_then(|id| self.position(&id))
            .unwrap_or(0)
            .min(self.rows.len().saturating_sub(1));
        self.select(at, cx);
        // The rows moved under it: the highlight moves with them rather than chasing them.
        self.snap_cursor();
        let end = self.items.len().min(24);
        self.fetch_icons(0..end, cx);
    }

    fn rebuild_items(&mut self) {
        self.items.clear();
        self.tops.clear();
        self.tops.push(0.0);
        let mut last = None;
        for at in 0..self.rows.len() {
            let section = self.rows[at].section;
            if last != Some(section) {
                self.push_item(Item::Header(section));
                last = Some(section);
            }
            self.push_item(Item::Row(at));
        }
    }

    fn push_item(&mut self, item: Item) {
        let top = self.tops.last().copied().unwrap_or(0.0) + item_height(item);
        self.items.push(item);
        self.tops.push(top);
    }

    /// The rows' height, without the room kept below them for the footer.
    pub(super) fn rows_height(&self) -> f32 {
        self.tops.last().copied().unwrap_or(0.0)
    }

    /// Which flattened items are in or near the scrolled viewport.
    pub(super) fn visible_items(&self, overdraw: usize) -> Range<usize> {
        let len = self.items.len();
        if len == 0 {
            return 0..0;
        }
        let scroll_top = (-f32::from(self.scroll.offset().y)).max(0.0);
        let scroll_bottom = scroll_top + LIST;
        let first = self.tops[1..=len].partition_point(|bottom| *bottom <= scroll_top);
        let end = self.tops[..len].partition_point(|top| *top < scroll_bottom);
        first.saturating_sub(overdraw)..end.saturating_add(overdraw).min(len)
    }

    /// Select row `at` (the last, past the end), bring it into view and move the highlight.
    pub(super) fn select(&mut self, at: usize, cx: &mut Context<Self>) {
        self.selected = at.min(self.rows.len().saturating_sub(1));
        if self.rows.is_empty() {
            self.cursor.set_target(0.0);
            cx.notify();
            return;
        }
        if let Some(item) = self.item_of_row(self.selected) {
            self.ensure_visible(item);
        }
        self.cursor.set_target(self.row_top(self.selected));
        // Home, End or a page away, the list jumps; a highlight flying in from off screen won't.
        if (self.cursor.target - self.cursor.value).abs() > 6.0 * ROW {
            self.snap_cursor();
        }
        cx.notify();
    }

    /// Moving the pointer over a row selects it; keyboard movement under a still pointer doesn't.
    pub(super) fn hover_row(&mut self, at: usize, cx: &mut Context<Self>) {
        if at != self.selected && self.panel.is_none() {
            self.select(at, cx);
        }
    }

    pub(super) fn entry(&self, at: usize) -> Option<&Entry> {
        let row = self.rows.get(at)?;
        self.entries.get(row.index)
    }

    pub(super) fn position(&self, id: &str) -> Option<usize> {
        (0..self.rows.len()).find(|&at| self.entry(at).is_some_and(|entry| entry.id == id))
    }

    fn item_of_row(&self, at: usize) -> Option<usize> {
        self.items.iter().position(|item| {
            if let Item::Row(row) = *item {
                row == at
            } else {
                false
            }
        })
    }

    /// Where row `at` starts in the whole list, below its rows and section headers.
    fn row_top(&self, at: usize) -> f32 {
        let Some(item) = self.item_of_row(at) else {
            return 0.0;
        };
        self.tops.get(item).copied().unwrap_or(0.0)
    }

    /// Keep the selected row inside the part of the list not covered by the footer.
    fn ensure_visible(&self, item: usize) {
        let Some(&top) = self.tops.get(item) else {
            return;
        };
        let bottom = self.tops.get(item + 1).copied().unwrap_or(top);
        let offset = (-f32::from(self.scroll.offset().y)).max(0.0);
        let target = if top < offset {
            top
        } else if bottom > offset + LIST {
            bottom - LIST
        } else {
            return;
        };
        self.scroll.set_offset(point(px(0.0), px(-target.max(0.0))));
    }

    fn snap_cursor(&mut self) {
        self.cursor.value = self.cursor.target;
        self.cursor.velocity = 0.0;
    }

    /// Ask for the shell icons of the first apps in `items`; already asked ones cost nothing.
    pub(super) fn fetch_icons(&mut self, items: Range<usize>, cx: &mut Context<Self>) {
        let size = (ICON * self.scale).round().max(1.0) as u32;
        let mut ids = Vec::new();
        for item in self.items.get(items).unwrap_or(&[]) {
            if let Item::Row(at) = *item
                && let Some(entry) = self.entry(at)
                && entry.kind == Kind::App
            {
                ids.push(entry.id.clone());
            }
            if ids.len() == 24 {
                break;
            }
        }
        self.icons
            .fetch(ids, size, cx, |palette: &mut Self| &mut palette.icons);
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
        let picker = self.emoji.as_mut().is_some_and(|picker| picker.step(dt));
        let moving = [&mut self.height, &mut self.cursor]
            .map(|spring| spring.step(dt))
            .contains(&true)
            || picker;
        self.last_frame = moving.then_some(now);
        if moving {
            window.request_animation_frame();
        } else if self.folding {
            // Not from inside the draw: the window is gone once this update ends.
            cx.spawn_in(window, async move |this, cx| {
                this.update_in(cx, |this, window, _| this.close(window))
                    .log_err();
            })
            .detach();
        }
        moving
    }
}

impl Render for Palette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.draw(window, cx)
    }
}
