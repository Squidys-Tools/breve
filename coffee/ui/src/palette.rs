//! What the palettes do alike: take the keyboard as they open, give it back as they go, and keep the
//! chosen row in sight.

use breve_core::panel::Step;
use coffee::*;

/// What a palette calls its search, its panel's search and its list.
pub struct Fields {
    pub search: &'static str,
    pub panel: &'static str,
    pub rows: &'static str,
}

/// How a palette is, as it is about to be drawn.
pub struct Now {
    pub open: bool,
    pub in_panel: bool,
    /// Counts each time the chosen row has to be brought into view.
    pub reveal: u32,
    /// Where the list is scrolled to, and where the chosen row wants it.
    pub offset: f32,
    pub to: f32,
}

/// How it was when last drawn.
#[derive(Default)]
pub struct Follow {
    open: bool,
    in_panel: bool,
    revealed: u32,
}

impl Follow {
    pub fn follow(&mut self, fields: &Fields, now: Now, cx: &mut Cx) {
        match (now.open, now.in_panel) {
            (false, _) if self.open => cx.blur(),
            (true, true) if !self.in_panel => cx.focus(fields.panel),
            (true, false) if self.in_panel || !self.open => cx.focus(fields.search),
            _ => {}
        }
        if now.open && self.revealed != now.reveal {
            self.revealed = now.reveal;
            if now.to != now.offset {
                cx.scroll_to(fields.rows, pt(0.0, now.to), false);
            }
        }
        (self.open, self.in_panel) = (now.open, now.in_panel);
    }
}

/// The keys that move through a palette's list.
pub const STEPS: [(&str, Step); 8] = [
    ("up", Step::Up),
    ("down", Step::Down),
    ("cmd-shift-p", Step::Up),
    ("cmd-n", Step::Down),
    ("pageup", Step::PageUp),
    ("pagedown", Step::PageDown),
    ("cmd-up", Step::First),
    ("cmd-down", Step::Last),
];
