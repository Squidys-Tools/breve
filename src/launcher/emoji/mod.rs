//! The launcher's emoji page, after Droppy's emoji picker: a search over every emoji in a grid,
//! the ones used most first. Its own shortcut (the Emoji picker kit's) opens the launcher on it;
//! from the launcher's list, "Emojis" turns to it and Esc turns back. Enter types the emoji into
//! the app that was in front on Windows, and copies it on Linux, where no app can type into another.
//! The rules are in `model::emoji`.

mod view;

use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::{ClipboardItem, Context, KeyDownEvent, ScrollHandle, Window, point, px};

use super::palette::{Page, Palette, now};
use super::store;
use crate::kit_shortcut::KitShortcut;
use crate::log;
use crate::os::hotkey::Slot;
use crate::os::{HWND, paste};
use model::emoji::grid::{Grid, Line, Move};
use model::emoji::{Block, Catalog, Emoji, Tone};
use model::hotkey::EMOJI_DEFAULT;
use model::spring::{Spring, SpringConfig};

pub(crate) static SHORTCUT: KitShortcut =
    KitShortcut::new(Slot::Emoji, "EmojiShortcut", EMOJI_DEFAULT, || {
        SHORTCUT.press()
    });

/// The launcher's row that turns to the emoji page, listed while the kit is on.
pub(crate) const ID: &str = "breve:emoji";

/// The skin tone and the grid's columns, as the kit's options have them.
static TONE: AtomicUsize = AtomicUsize::new(0);
static COLUMNS: AtomicUsize = AtomicUsize::new(view::COLUMNS_DEFAULT);

pub(crate) fn configure(tone: usize, columns: usize) {
    TONE.store(tone, Ordering::Relaxed);
    COLUMNS.store(columns, Ordering::Relaxed);
}

/// How many of the most used break ties in a search.
const USED: usize = 100;

/// The emoji page's state, while the launcher shows it.
pub(super) struct Picker {
    catalog: Catalog,
    layout: view::Layout,
    query: String,
    /// The listed emoji, as indexes into the catalog, in the grid's cell order.
    cells: Vec<usize>,
    blocks: Vec<Block>,
    grid: Grid,
    lines: Vec<(Line, f32)>,
    selected: usize,
    scroll: ScrollHandle,
    /// The highlight, sliding to the selected cell.
    cursor_x: Spring,
    cursor_y: Spring,
    /// Turned to from the launcher's list, which Esc turns back to; else Esc folds.
    back: bool,
}

impl Picker {
    pub(super) fn new(back: bool) -> Picker {
        let mut picker = Picker {
            catalog: Catalog::new(Tone::at(TONE.load(Ordering::Relaxed))),
            layout: view::Layout::new(COLUMNS.load(Ordering::Relaxed)),
            query: String::new(),
            cells: Vec::new(),
            blocks: Vec::new(),
            grid: Grid::new(1, []),
            lines: Vec::new(),
            selected: 0,
            scroll: ScrollHandle::new(),
            cursor_x: Spring::new(0.0, SpringConfig::ISLAND),
            cursor_y: Spring::new(0.0, SpringConfig::ISLAND),
            back,
        };
        picker.refilter(None);
        picker
    }

    /// List what the query finds. `held`: keep the selection on that emoji (its default-tone
    /// glyph) where it is still listed, as after pinning it; else start from the top.
    fn refilter(&mut self, held: Option<&str>) {
        let used = store::emoji_frecency().top(now(), USED);
        let used: Vec<&str> = used.iter().map(String::as_str).collect();
        let pins = store::emoji_pins();
        let pins: Vec<&str> = pins.ids().iter().map(String::as_str).collect();
        let columns = self.layout.columns;
        self.blocks = self.catalog.listed(&self.query, &pins, &used, 2 * columns);
        self.cells = (self.blocks.iter())
            .flat_map(|block| block.emojis.iter().copied())
            .collect();
        self.grid = Grid::new(columns, self.blocks.iter().map(|block| block.emojis.len()));
        self.lines = self.grid.lines(view::HEADER, self.layout.pitch);
        let at = held.and_then(|id| {
            (0..self.cells.len()).find(|&cell| self.emoji(cell).is_some_and(|emoji| emoji.id == id))
        });
        if at.is_none() {
            self.scroll.set_offset(point(px(0.0), px(0.0)));
        }
        self.selected = at.unwrap_or(0);
        self.aim(at.is_none());
    }

    pub(super) fn emoji(&self, cell: usize) -> Option<&Emoji> {
        self.catalog.get(*self.cells.get(cell)?)
    }

    /// Point the highlight at the selected cell, at once with `snap`, and scroll it into view.
    fn aim(&mut self, snap: bool) {
        let pitch = self.layout.pitch;
        let top = self.grid.top(self.selected, view::HEADER, pitch);
        let left = self.grid.column(self.selected) as f32 * pitch;
        self.cursor_x.set_target(left);
        self.cursor_y.set_target(top);
        // Far away, the grid jumps; a highlight flying in from off screen won't.
        if snap || (self.cursor_y.target - self.cursor_y.value).abs() > 4.0 * pitch {
            for spring in [&mut self.cursor_x, &mut self.cursor_y] {
                spring.value = spring.target;
                spring.velocity = 0.0;
            }
        }
        let offset = (-f32::from(self.scroll.offset().y)).max(0.0);
        // The first row of a section brings its heading with it.
        let wanted_top = if self.grid.moved(self.selected, Move::Up) == self.selected
            || top - view::HEADER < offset
        {
            top - view::HEADER
        } else {
            top
        };
        let target = if wanted_top < offset {
            wanted_top
        } else if top + pitch > offset + view::GRID {
            top + pitch - view::GRID
        } else {
            return;
        };
        self.scroll.set_offset(point(px(0.0), px(-target.max(0.0))));
    }

    fn select(&mut self, cell: usize) {
        self.selected = cell.min(self.cells.len().saturating_sub(1));
        self.aim(false);
    }

    /// Step the highlight's springs; whether it still moves.
    pub(super) fn step(&mut self, dt: f32) -> bool {
        [&mut self.cursor_x, &mut self.cursor_y]
            .map(|spring| spring.step(dt))
            .contains(&true)
    }
}

impl Palette {
    /// The emoji page's state, while the launcher shows it.
    pub(super) fn picker(&self) -> Option<&Picker> {
        match &self.page {
            Page::Emoji(picker) => Some(picker),
            Page::List | Page::History(_) => None,
        }
    }

    pub(super) fn picker_mut(&mut self) -> Option<&mut Picker> {
        match &mut self.page {
            Page::Emoji(picker) => Some(picker),
            Page::List | Page::History(_) => None,
        }
    }

    /// Turn to the emoji page. `back`: from the list, which Esc turns back to.
    pub(super) fn show_emoji(&mut self, back: bool, cx: &mut Context<Self>) {
        self.panel = None;
        self.page = Page::Emoji(Box::new(Picker::new(back)));
        cx.notify();
    }

    /// The emoji at `cell` was chosen: type it where the launcher came from (on Windows) or copy
    /// it (`copy`, or on Linux), then go.
    pub(super) fn choose_emoji(
        &mut self,
        cell: usize,
        copy: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(emoji) = self.picker().and_then(|picker| picker.emoji(cell)).copied() else {
            return;
        };
        store::record_emoji(emoji.id, now());
        let glyph = emoji.glyph.to_owned();
        if copy || !TYPES {
            cx.write_to_clipboard(ClipboardItem::new_string(glyph));
            self.fold(cx, true);
            return;
        }
        let previous = self.previous;
        self.close(window);
        // Typing waits for that app to come back to the front.
        std::thread::spawn(move || {
            if !paste::type_into(HWND(previous as *mut _), &glyph) {
                log("emoji not typed: the app in front did not come back");
            }
        });
    }

    /// Pin the selected emoji, or unpin it; the selection stays on it.
    pub(super) fn pin_emoji(&mut self, cx: &mut Context<Self>) {
        let Some(picker) = self.picker_mut() else {
            return;
        };
        let Some(id) = picker.emoji(picker.selected).map(|emoji| emoji.id) else {
            return;
        };
        store::toggle_emoji_pin(id);
        picker.refilter(Some(id));
        cx.notify();
    }

    fn move_emoji_pin(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(picker) = self.picker_mut() else {
            return;
        };
        let Some(id) = picker.emoji(picker.selected).map(|emoji| emoji.id) else {
            return;
        };
        if store::move_emoji_pin(id, delta) {
            picker.refilter(Some(id));
            cx.notify();
        }
    }

    pub(super) fn hover_emoji(&mut self, cell: usize, cx: &mut Context<Self>) {
        if let Some(picker) = self.picker_mut()
            && picker.selected != cell
        {
            picker.select(cell);
            cx.notify();
        }
    }

    pub(super) fn on_emoji_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(picker) = self.picker_mut() else {
            return;
        };
        let key = &event.keystroke;
        let ctrl = key.modifiers.control;
        let command = ctrl || key.modifiers.alt || key.modifiers.platform;
        let altgr = ctrl && key.modifiers.alt && !key.modifiers.platform;
        let page = (view::GRID / picker.layout.pitch) as usize;
        if ctrl && key.modifiers.shift {
            match key.key.as_str() {
                "f" => return self.pin_emoji(cx),
                "up" => return self.move_emoji_pin(-1, cx),
                "down" => return self.move_emoji_pin(1, cx),
                _ => {}
            }
        }
        let step = match key.key.as_str() {
            "left" => Some(Move::Left),
            "right" => Some(Move::Right),
            "up" => Some(Move::Up),
            "down" => Some(Move::Down),
            "pageup" => Some(Move::PageUp(page)),
            "pagedown" => Some(Move::PageDown(page)),
            "home" if picker.query.is_empty() => Some(Move::Home),
            "end" if picker.query.is_empty() => Some(Move::End),
            _ => None,
        };
        cx.stop_propagation();
        if let Some(step) = step {
            let cell = picker.grid.moved(picker.selected, step);
            picker.select(cell);
            cx.notify();
            return;
        }
        match key.key.as_str() {
            "escape" if !picker.query.is_empty() => picker.query.clear(),
            "escape" if picker.back => return self.leave_page(cx),
            "escape" => {
                self.fold(cx, true);
                return;
            }
            "enter" => {
                let at = picker.selected;
                return self.choose_emoji(at, ctrl, window, cx);
            }
            "c" if ctrl => {
                let at = picker.selected;
                return self.choose_emoji(at, true, window, cx);
            }
            "backspace" if picker.query.is_empty() && picker.back => {
                return self.leave_page(cx);
            }
            "backspace" => {
                picker.query.pop();
            }
            "space" if !command => picker.query.push(' '),
            _ => match key.key_char.as_deref() {
                Some(typed) if (!command || altgr) && !typed.chars().any(char::is_control) => {
                    picker.query.push_str(typed);
                }
                _ => return,
            },
        }
        picker.refilter(None);
        cx.notify();
    }
}

/// Whether Enter types the emoji into the app in front. Wayland lets no app send another keys.
const TYPES: bool = cfg!(windows);
