//! Where the lock screen puts things, in logical pixels of one screen: the clock above the middle,
//! the player's card near the bottom, the password field between them when it shows.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn center(self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Previous,
    PlayPause,
    Next,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// How much smaller than its designed size everything is drawn, on a screen too small for it;
    /// text and corners follow it.
    pub zoom: f32,
    /// The date's line and the clock's, as the text's boxes: centred in them.
    pub date: Rect,
    pub clock: Rect,
    pub clock_size: f32,
    pub date_size: f32,
    pub field: Rect,
    pub card: Rect,
    pub art: Rect,
    /// The title and artist's column, beside the art.
    pub text: Rect,
    pub bar: Rect,
    pub previous: Rect,
    pub play_pause: Rect,
    pub next: Rect,
}

/// The screen the sizes below are made for; a smaller one zooms everything down to fit.
const FIT: (f32, f32) = (520.0, 660.0);
const CARD_WIDTH: f32 = 480.0;
const CARD_HEIGHT: f32 = 212.0;
const PAD: f32 = 20.0;
const ART: f32 = 92.0;
const BUTTON: f32 = 44.0;
const BUTTON_GAP: f32 = 28.0;

impl Layout {
    pub fn new(width: f32, height: f32) -> Self {
        let zoom = (width / FIT.0).min(height / FIT.1).min(1.0);
        Self::designed(width / zoom, height / zoom).zoomed(zoom)
    }

    fn zoomed(self, zoom: f32) -> Self {
        let rect = |r: Rect| Rect {
            x: r.x * zoom,
            y: r.y * zoom,
            w: r.w * zoom,
            h: r.h * zoom,
        };
        Self {
            zoom,
            date: rect(self.date),
            clock: rect(self.clock),
            clock_size: self.clock_size * zoom,
            date_size: self.date_size * zoom,
            field: rect(self.field),
            card: rect(self.card),
            art: rect(self.art),
            text: rect(self.text),
            bar: rect(self.bar),
            previous: rect(self.previous),
            play_pause: rect(self.play_pause),
            next: rect(self.next),
        }
    }

    fn designed(width: f32, height: f32) -> Self {
        let clock_size = (height * 0.15).clamp(64.0, 200.0);
        let date_size = (clock_size * 0.19).clamp(16.0, 36.0);
        let middle = width / 2.0;
        let clock_top = height * 0.13 + date_size * 1.6;
        let clock = Rect {
            x: middle - clock_size * 2.0,
            y: clock_top,
            w: clock_size * 4.0,
            h: clock_size * 1.1,
        };
        let date = Rect {
            x: clock.x,
            y: height * 0.13,
            w: clock.w,
            h: date_size * 1.4,
        };
        let field = Rect {
            x: middle - 160.0,
            y: clock.y + clock.h + height * 0.04,
            w: 320.0,
            h: 52.0,
        };
        let card_w = CARD_WIDTH.min(width - 32.0);
        let card = Rect {
            x: (width - card_w) / 2.0,
            y: (height - CARD_HEIGHT - height * 0.07).max(field.y + field.h + 16.0),
            w: card_w,
            h: CARD_HEIGHT,
        };
        let art = Rect {
            x: card.x + PAD,
            y: card.y + PAD,
            w: ART,
            h: ART,
        };
        let text = Rect {
            x: art.x + ART + 16.0,
            y: art.y,
            w: card.x + card.w - PAD - (art.x + ART + 16.0),
            h: ART,
        };
        let bar = Rect {
            x: card.x + PAD,
            y: art.y + ART + 20.0,
            w: card.w - PAD * 2.0,
            h: 4.0,
        };
        let row = bar.y + bar.h + 22.0;
        let (centre, _) = card.center();
        let button = |step: f32| Rect {
            x: centre + step * (BUTTON + BUTTON_GAP) - BUTTON / 2.0,
            y: row,
            w: BUTTON,
            h: BUTTON,
        };
        Self {
            zoom: 1.0,
            date,
            clock,
            clock_size,
            date_size,
            field,
            card,
            art,
            text,
            bar,
            previous: button(-1.0),
            play_pause: button(0.0),
            next: button(1.0),
        }
    }

    pub fn button_at(&self, x: f32, y: f32) -> Option<Button> {
        [
            (self.previous, Button::Previous),
            (self.play_pause, Button::PlayPause),
            (self.next, Button::Next),
        ]
        .into_iter()
        .find_map(|(rect, button)| rect.contains(x, y).then_some(button))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_sit_inside_the_card_and_apart() {
        for (w, h) in [
            (1920.0, 1080.0),
            (1366.0, 768.0),
            (2560.0, 1440.0),
            (400.0, 700.0),
        ] {
            let layout = Layout::new(w, h);
            let buttons = [layout.previous, layout.play_pause, layout.next];
            for button in buttons {
                assert!(layout.card.contains(button.x, button.y), "{w}x{h}");
                assert!(
                    layout
                        .card
                        .contains(button.x + button.w - 1.0, button.y + button.h - 1.0),
                    "{w}x{h}"
                );
            }
            assert!(buttons[0].x + buttons[0].w < buttons[1].x);
            assert!(buttons[1].x + buttons[1].w < buttons[2].x);
        }
    }

    #[test]
    fn the_card_and_field_fit_the_screen_without_touching() {
        for (w, h) in [
            (1920.0, 1080.0),
            (1366.0, 768.0),
            (1280.0, 720.0),
            (640.0, 360.0),
            (400.0, 700.0),
        ] {
            let layout = Layout::new(w, h);
            assert!(layout.card.x >= 0.0 && layout.card.x + layout.card.w <= w);
            assert!(layout.card.y + layout.card.h <= h);
            assert!(layout.field.y + layout.field.h <= layout.card.y);
        }
    }

    #[test]
    fn a_click_finds_its_button() {
        let layout = Layout::new(1920.0, 1080.0);
        let (x, y) = layout.next.center();
        assert_eq!(layout.button_at(x, y), Some(Button::Next));
        assert_eq!(
            layout.button_at(layout.card.x + 2.0, layout.card.y + 2.0),
            None
        );
    }
}
