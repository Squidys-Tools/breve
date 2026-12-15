//! The launcher's emoji page, after Droppy's emoji picker: a search over every emoji in a grid,
//! the ones used most first. Its own shortcut (the Emoji picker kit's) opens the launcher on it;
//! from the launcher's list, "Emojis" turns to it and Esc turns back. Enter types the emoji into
//! the app that was in front on Windows, and copies it on Linux, where no app can type into another.
//! The rules are in `model::emoji`.

mod view;

use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::{ClipboardItem, Context, KeyDownEvent, ScrollHandle, Window, point, px};

use super::palette::{Palette, now};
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

/// The skin tone, as the kit's option has it.
static TONE: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn set_tone(tone: usize) {
    TONE.store(tone, Ordering::Relaxed);
}

/// Whether the kit is on: its shortcut is registered exactly then.
pub(crate) fn enabled() -> bool {
    SHORTCUT.is_on()
}

/// Two rows of the most used.
const FREQUENT: usize = 2 * view::COLUMNS;

/// The emoji page's state, while the launcher shows it.
pub(super) struct Picker {
    catalog: Catalog,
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
            query: String::new(),
            cells: Vec::new(),
            blocks: Vec::new(),
            grid: Grid::new(view::COLUMNS, []),
            lines: Vec::new(),
            selected: 0,
            scroll: ScrollHandle::new(),
            cursor_x: Spring::new(0.0, SpringConfig::ISLAND),
            cursor_y: Spring::new(0.0, SpringConfig::ISLAND),
            back,
        };
        picker.refilter();
        picker
    }

    fn refilter(&mut self) {
        let frequent = store::emoji_frecency().top(now(), FREQUENT);
        let frequent: Vec<&str> = frequent.iter().map(String::as_str).collect();
        self.blocks = self.catalog.listed(&self.query, &frequent);
        self.cells = (self.blocks.iter())
            .flat_map(|block| block.emojis.iter().copied())
            .collect();
        self.grid = Grid::new(
            view::COLUMNS,
            self.blocks.iter().map(|block| block.emojis.len()),
        );
        self.lines = self.grid.lines(view::HEADER, view::CELL);
        self.scroll.set_offset(point(px(0.0), px(0.0)));
        self.selected = 0;
        self.aim(true);
    }

    pub(super) fn emoji(&self, cell: usize) -> Option<&Emoji> {
        self.catalog.get(*self.cells.get(cell)?)
    }

    /// Point the highlight at the selected cell, at once with `snap`, and scroll it into view.
    fn aim(&mut self, snap: bool) {
        let top = self.grid.top(self.selected, view::HEADER, view::CELL);
        let left = self.grid.column(self.selected) as f32 * view::CELL;
        self.cursor_x.set_target(left);
        self.cursor_y.set_target(top);
        // Far away, the grid jumps; a highlight flying in from off screen won't.
        if snap || (self.cursor_y.target - self.cursor_y.value).abs() > 4.0 * view::CELL {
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
        } else if top + view::CELL > offset + view::GRID {
            top + view::CELL - view::GRID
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
    /// Turn to the emoji page. `back`: from the list, which Esc turns back to.
    pub(super) fn show_emoji(&mut self, back: bool, cx: &mut Context<Self>) {
        self.panel = None;
        self.emoji = Some(Picker::new(back));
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
        let Some(emoji) = self
            .emoji
            .as_ref()
            .and_then(|picker| picker.emoji(cell))
            .copied()
        else {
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

    pub(super) fn hover_emoji(&mut self, cell: usize, cx: &mut Context<Self>) {
        if let Some(picker) = self.emoji.as_mut()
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
        let Some(picker) = self.emoji.as_mut() else {
            return;
        };
        let key = &event.keystroke;
        let ctrl = key.modifiers.control;
        let command = ctrl || key.modifiers.alt || key.modifiers.platform;
        let altgr = ctrl && key.modifiers.alt && !key.modifiers.platform;
        let page = (view::GRID / view::CELL) as usize;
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
            "escape" if picker.back => return self.leave_emoji(cx),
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
                return self.leave_emoji(cx);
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
        picker.refilter();
        cx.notify();
    }
}

/// Whether Enter types the emoji into the app in front. Wayland lets no app send another keys.
const TYPES: bool = cfg!(windows);
