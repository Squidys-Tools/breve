//! What is playing, in the parts that the notch's player and the floating one are both made of.

use breve_core::player::{Act as Press, Press as Button};
use breve_core::{Act, App};
use coffee::*;
use model::media::{Repeat, Touch, clock};

use crate::style::*;
use crate::{Acts, Icon, icon};

const TIME: f32 = 48.0;

/// What plays over who plays it, or that nothing does.
pub fn titles(app: &App, title_size: f32, artist_size: f32, hint: &str) -> Node {
    let card = app.player.playing.card();
    let (title, artist) = match &card {
        Some(card) => (card.title, card.artist.unwrap_or("")),
        None => ("Nothing playing", hint),
    };
    let color = if card.is_some() { INK } else { DIM };
    let artist = text(artist).size(artist_size).color(DIM).truncate();
    col()
        .grow()
        .gap(1)
        .child(
            text(title)
                .size(title_size)
                .weight(600)
                .color(color)
                .truncate(),
        )
        .child(artist)
}

/// The art, or an empty well.
pub fn picture(art: Option<&Pixels>, side: f32, radius: f32) -> Node {
    match art {
        Some(art) => image(art).w(side).h(side).shrink(0.0).rounded(radius),
        None => row()
            .w(side)
            .h(side)
            .shrink(0.0)
            .rounded(radius)
            .bg(rgba(0xffffff14))
            .items_center()
            .justify_center()
            .child(icon(Icon::Headphones, side * 0.42, DIM)),
    }
}

/// The level bars, in the art's own colour.
pub fn bars(app: &App, height: f32, width: f32) -> Node {
    let accent = (app.player.art.as_ref()).and_then(breve_core::Picture::accent);
    let color = accent.map_or(rgb(0xebebeb), |[r, g, b]| {
        rgb(u32::from_be_bytes([0, r, g, b]))
    });
    row()
        .h(height)
        .shrink(0.0)
        .items_center()
        .gap(width * 0.75)
        .children(app.player.bars().map(|level| {
            row()
                .w(width)
                .h((height * level).max(width))
                .rounded_full()
                .bg(color)
        }))
}

/// Where the song is, `wide` in all, with its bar to seek by. `key` keeps the bar apart from another's.
pub fn timeline<V: Acts>(app: &App, key: &str, wide: f32) -> Node {
    let bar_wide = wide - 2.0 * TIME;
    let player = &app.player;
    let progress = player.playing.progress(app.now());
    let seeks = progress.is_some() && player.playing.card().is_some_and(|card| card.controls.seek);
    let (passed, left, share) = match progress {
        Some(progress) => {
            let shown = player.seek.shown(progress);
            let left = format!("−{}", clock(shown.remaining()));
            (clock(shown.elapsed), left, player.seek.fraction(progress))
        }
        None => (String::new(), String::new(), 0.0),
    };
    let swell = player.seek.swell();
    let time = |value: String| words(value).font(Font::TABULAR).color(DIM).w(TIME);
    let bar = row()
        .w_full()
        .h(8.0 + 4.0 * swell)
        .rounded_full()
        .bg(rgba(0xffffff26))
        .clip()
        .child(
            row()
                .w(bar_wide * share)
                .h_full()
                .bg(INK.alpha((0.6 + 0.35 * swell).clamp(0.0, 1.0))),
        );
    let touch = |touch: Touch| Act::Player(Press::Touch(touch));
    let track = row()
        .key(key)
        .w(bar_wide)
        .h(24)
        .items_center()
        .child(bar)
        .when(seeks, |n| {
            n.cursor(Cursor::Pointer)
                .ax(Role::Slider)
                .label("Position")
                .on_hover(move |this: &mut V, e, cx| {
                    this.act(touch(Touch::Over(e.value > 0.0)), cx);
                })
                .on_drag(move |this: &mut V, e, cx| {
                    let at = e.pos.x / bar_wide;
                    let what = match e.phase {
                        Phase::Began => Touch::Press(at),
                        Phase::Ended => Touch::LetGo,
                        _ => Touch::Drag(at),
                    };
                    this.act(touch(what), cx);
                })
        });
    row()
        .h(24)
        .items_center()
        .child(time(passed))
        .child(track)
        .child(time(left).text_end())
}

/// The song's buttons, each `wide`.
pub fn buttons<V: Acts>(app: &App, wide: f32) -> Node {
    let card = app.player.playing.card();
    let controls = card.map(|card| card.controls).unwrap_or_default();
    let playing = card.is_some_and(|card| card.playing);
    let media = [
        (
            Button::Previous,
            Icon::Previous,
            controls.previous,
            26.0,
            "Previous",
        ),
        (
            Button::PlayPause,
            if playing { Icon::Pause } else { Icon::Play },
            controls.play_pause,
            30.0,
            if playing { "Pause" } else { "Play" },
        ),
        (Button::Next, Icon::Next, controls.next, 26.0, "Next"),
    ]
    .map(|(press, glyph, on, side, name)| key::<V>(press, glyph, INK, on, (wide, side), name));
    let mode = |press, glyph, on, name| {
        key::<V>(
            press,
            glyph,
            if on { INK } else { DIM },
            true,
            (wide * 0.75, 20.0),
            name,
        )
    };
    let shuffle = controls
        .shuffle
        .map(|on| mode(Button::Shuffle, Icon::Shuffle, on, "Shuffle"));
    let repeat = controls.repeat.map(|repeat| {
        let glyph = if repeat == Repeat::Track {
            Icon::RepeatOne
        } else {
            Icon::Repeat
        };
        mode(
            Button::Repeat(repeat.next()),
            glyph,
            repeat != Repeat::Off,
            "Repeat",
        )
    });
    let close = shuffle.is_some() || repeat.is_some();
    row()
        .justify_center()
        .gap(if close { 6 } else { 14 })
        .child(shuffle)
        .children(media)
        .child(repeat)
}

/// One of the player's buttons: `size` is its width and its icon's.
pub fn key<V: Acts>(
    press: Button,
    glyph: Icon,
    color: Color,
    on: bool,
    size: (f32, f32),
    name: &str,
) -> Node {
    let base = row()
        .w(size.0)
        .h(36)
        .rounded(10)
        .items_center()
        .justify_center()
        .label(name)
        .child(icon(glyph, size.1, color));
    if !on {
        return base.opacity(0.3);
    }
    base.cursor(Cursor::Pointer)
        .hover(|n| n.bg(FACE))
        .active(|n| n.bg(LIT))
        .on_click(move |this: &mut V, _, cx| this.act(Act::Player(Press::Press(press)), cx))
}
