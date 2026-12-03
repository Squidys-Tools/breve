//! How the words look, after Apple Music's: big bold lines, left-aligned, the one being sung
//! white and those to come fading out below it, the one just sung faint above. On each new line
//! the column glides up. GPUI has no blur for text, so the fading is opacity alone.

use gpui::{
    ClickEvent, Context, Div, FontWeight, MouseButton, ScrollHandle, Stateful, div, prelude::*, px,
    rgba,
};

use super::State;
use crate::droplets::keep_press;
use crate::icons::{self, Icon};
use crate::{Island, log};
use model::lyrics::Song;
use model::spring::{Spring, SpringConfig};

/// The header's and the notes' colours.
const DIM: u32 = 0xffffff73;
const FAINT: u32 = 0xffffff4d;
/// Shown for a pause between verses, and before the first line.
const REST: &str = "• • •";
/// The opacity of the line just sung, the one being sung, then each to come; past the last, the
/// line fading in from below.
const ALPHA: [f32; 6] = [0.22, 1.0, 0.45, 0.3, 0.2, 0.14];
const ENTERING: f32 = 0.08;
/// Lines to come drawn below the one being sung; the column clips what doesn't fit.
const AHEAD: usize = ALPHA.len() - 2;
/// Critically damped: the column settles without bouncing past its line.
const GLIDE: SpringConfig = SpringConfig {
    stiffness: 170.0,
    damping: 26.0,
    mass: 1.0,
};

/// The size of the words, on the card and in the pane.
#[derive(Clone, Copy)]
pub(super) struct Look {
    size: f32,
    line: f32,
    gap: f32,
}

pub(super) const CARD: Look = Look {
    size: 14.0,
    line: 17.0,
    gap: 5.0,
};
pub(super) const PANE: Look = Look {
    size: 17.0,
    line: 21.0,
    gap: 8.0,
};

/// The column's glide up to a new line: how far it is still below its place, from how far.
pub(super) struct Glide {
    spring: Spring,
    from: f32,
}

impl Default for Glide {
    fn default() -> Self {
        Self {
            spring: Spring::new(0.0, GLIDE),
            from: 0.0,
        }
    }
}

impl Glide {
    /// The new line starts `by` below its place, where the line it follows was.
    pub(super) fn start(&mut self, by: f32) {
        self.spring = Spring::new(by, GLIDE);
        self.spring.set_target(0.0);
        self.from = by;
    }

    /// A seek or another song: the column jumps to its place.
    pub(super) fn stop(&mut self) {
        *self = Self::default();
    }

    pub(super) fn step(&mut self, dt: f32) -> bool {
        self.spring.step(dt)
    }

    /// How much of the glide is left: 1 as it starts, 0 at rest.
    fn left(&self) -> f32 {
        match self.from > 0.0 {
            true => (self.spring.value / self.from).clamp(0.0, 1.0),
            false => 0.0,
        }
    }
}

/// The words around `current`, sung at the top under the line before; before the first line, a
/// rest. Its children are the line before, the one being sung and those to come, in that order,
/// so `lines` knows where each was drawn.
pub(super) fn column(
    texts: &[String],
    current: Option<usize>,
    look: Look,
    glide: &Glide,
    lines: &ScrollHandle,
) -> Div {
    let before = current
        .and_then(|at| at.checked_sub(1))
        .and_then(|at| texts.get(at))
        .map_or("", |text| text.as_str());
    let sung = current
        .and_then(|at| texts.get(at))
        .map(String::as_str)
        .filter(|text| !text.is_empty())
        .unwrap_or(REST);
    let ahead = (texts.iter().skip(current.map_or(0, |at| at + 1)))
        .filter(|text| !text.is_empty())
        .take(AHEAD);
    let left = glide.left();
    // Each line eases from the look of the place it held to that of the place it now has.
    let alpha = |slot: usize| {
        let from = ALPHA.get(slot + 1).copied().unwrap_or(ENTERING);
        ALPHA[slot] + (from - ALPHA[slot]) * left
    };
    let line = |text: &str, slot: usize, clamp: usize| {
        div()
            .flex_shrink_0()
            .text_size(px(look.size))
            .line_height(px(look.line))
            .font_weight(FontWeight::BOLD)
            .text_color(gpui::white().opacity(alpha(slot)))
            .line_clamp(clamp)
            .text_ellipsis()
            .child(text.to_owned())
    };
    let rows = div()
        .id("lyrics-lines")
        .track_scroll(lines)
        .relative()
        .top(px(glide.spring.value))
        .flex()
        .flex_col()
        .gap(px(look.gap))
        // A line's height, its last line at the bottom: the rest overflows above, where the
        // column clips it, so the whole of a long line slides out as the column glides.
        .child(
            div()
                .h(px(look.line))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .justify_end()
                .child(line(before, 0, 2)),
        )
        .child(line(sung, 1, 3))
        .children((ahead.zip(2..)).map(|(text, slot)| line(text, slot, 2)));
    div().flex_1().min_h(px(0.0)).overflow_hidden().child(rows)
}

/// The card's header: the note, the song's title and artist.
pub(super) fn header(song: Option<&Song>) -> Div {
    let title = match song {
        Some(song) if song.artist.is_empty() => song.title.clone(),
        Some(song) => format!("{} · {}", song.title, song.artist),
        None => "Lyrics".into(),
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .flex_shrink_0()
        .child(icons::icon(Icon::Music, 11.0, rgba(DIM)).flex_shrink_0())
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_size(px(10.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgba(DIM))
                .child(title),
        )
}

/// What there is instead of words: looking, none, instrumental.
pub(super) fn note(text: &'static str, look: Look) -> Div {
    div()
        .flex_1()
        .flex()
        .items_center()
        .text_size(px(look.size))
        .font_weight(FontWeight::BOLD)
        .text_color(rgba(FAINT))
        .child(text)
}

/// After the player's title: opens the words beside the player, and shows that they are open.
pub(super) fn badge(open: bool, cx: &mut Context<Island>) -> Stateful<Div> {
    let (fill, hover, glyph) = match open {
        true => (0xffffffff, 0xffffffff, 0x000000ff),
        false => (0xffffff2e, 0xffffff4d, 0xffffffd9),
    };
    div()
        .id("lyrics-badge")
        .flex_shrink_0()
        .size(px(16.0))
        .rounded(px(4.0))
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(fill))
        .text_size(px(10.0))
        .line_height(px(10.0))
        .font_weight(FontWeight::BOLD)
        .text_color(rgba(glyph))
        .cursor_pointer()
        .hover(move |style| style.bg(rgba(hover)))
        .on_mouse_down(MouseButton::Left, cx.listener(keep_press))
        .on_click(cx.listener(|island, _: &ClickEvent, _window, cx| {
            cx.stop_propagation();
            island.update_droplet(cx, |lyrics: &mut State, _, _| {
                log(&format!("lyrics pane {}", !lyrics.open));
                lyrics.toggle()
            });
        }))
        .child("L")
}
