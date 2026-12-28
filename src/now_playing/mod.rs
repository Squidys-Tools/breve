//! Now Playing on the island: the player on Home, the page a notch opened to look shows first (art,
//! title and artist, the progress bar, the buttons), laid out after Droppy's, and, while something
//! plays, the peek's hint (art and title). With nothing playing it keeps its place, empty. Pulled
//! out of the open notch, the player floats in a window of its own ([`floating`]). The rules are in `model::media`, the system session in `session`.

#[cfg(windows)]
mod art;
#[cfg(target_os = "linux")]
#[path = "../linux/now_playing/art.rs"]
pub(crate) mod art;
mod bars;
mod buttons;
pub(crate) mod floating;
mod parts;
#[cfg(windows)]
pub(crate) mod session;
#[cfg(target_os = "linux")]
#[path = "../linux/now_playing/session.rs"]
pub(crate) mod session;
mod timeline;

use std::cell::Cell;
use std::sync::Arc;
use std::time::Instant;

use crate::os::HWND;
use gpui::{
    AnyElement, App, Context, Div, Entity, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, RenderImage, ScrollHandle, Stateful, div, point, prelude::*, px,
    rgba,
};

use crate::booking::Booking;
use crate::frame::Glass;
use crate::now_playing::art::ArtSizes;
use crate::now_playing::bars::Bars;
use crate::now_playing::buttons::{pop_out, pressing, switch};
use crate::now_playing::parts::{DIM, art, has_modes, picture, transport};
use crate::now_playing::session as media;
use crate::now_playing::timeline::{Under, timeline};
use crate::{Island, icon, log};
use model::marquee;
use model::media::{Card, Controls, Event, NowPlaying, Progress, Seek, Touch};

/// The art's side in the player; the peek shows it smaller.
const ART: f32 = 48.0;
const PEEK_ART: f32 = 20.0;
const PAD: f32 = 16.0;
/// The player's height, padding included: what the open notch grows by while it shows.
pub const HEIGHT: f32 = 14.0 + ART + 12.0 + 12.0 + 10.0 + BUTTON.1 + 10.0;
const BUTTON: (f32, f32) = (48.0, 36.0);
/// Shuffle and repeat, narrower than the media buttons beside them.
const MODE_WIDTH: f32 = 36.0;
/// The sound output's button, narrow enough to clear the repeat button's glyph.
const OUTPUT_WIDTH: f32 = 32.0;
/// How far a press on the player travels before it pulls the player out of the notch.
const PULL: f32 = 10.0;

/// What the system's media session is playing, and its art.
#[derive(Default)]
pub struct Media {
    pub now: NowPlaying,
    art: Option<Arc<RenderImage>>,
    /// The bars' colour, from the art.
    accent: Option<[u8; 3]>,
    /// The pointer on the progress bar.
    seek: Seek,
    /// The progress bar's next second.
    ticking: Booking,
    bars: Bars,
    /// The bars' next frame.
    metering: Booking,
    /// The player's title line, scrolled when the title is too long for it.
    title: ScrollHandle,
    /// When this track's title was first shown, and whether its next scroll step is booked.
    title_shown: Cell<Option<Instant>>,
    scrolling: Booking,
    /// Where the left button went down on the player: moved far enough, it pulls it out.
    pull: Option<Point<Pixels>>,
    /// The floating player; none without its window.
    floating: Option<floating::Handle>,
}

/// What of the island is on screen, as the island decides it: Now Playing books redraws only
/// for what is.
#[derive(Clone, Copy)]
pub(crate) struct Shown {
    /// The island is not hidden.
    pub(crate) open: bool,
    pub(crate) tray: bool,
    /// The open notch shows the player.
    pub(crate) player: bool,
    pub(crate) peek: bool,
}

/// What the island must do in turn for a change Now Playing made.
pub(crate) enum Effect {
    /// A button took the left button: no chip is being pressed.
    Pressed,
    /// The session changed: the open notch springs to its page's size.
    Refit,
    /// The player left the open notch to float: the notch folds.
    PulledOut,
}

/// Start watching the system's media session, unless `BREVE_NO_MEDIA` is set, and make the
/// floating player's window, glazed with `glass`, handing the foreground back to `previous`.
pub fn start(cx: &mut App, island: &Entity<Island>, glass: Glass, black: bool, previous: HWND) {
    if crate::config::get().no_media {
        return;
    }
    let scale = island.read(cx).scale;
    let sizes = ArtSizes {
        art: (ART * scale).round() as u32,
        cover: (floating::COVER * scale).round() as u32,
    };
    let island = island.clone();
    // Watching starts once the player can hear the first track.
    floating::open(cx, glass, black, previous, move |player, cx| {
        island.update(cx, |island, _| island.media.floating = player);
        crate::app::forward(cx, &island, media::spawn(sizes), |island, update, cx| {
            island.media_to_kits(&update.event, cx);
            island.update_media(cx, |media, shown, cx| media.apply(update, shown, cx));
        });
    });
}

impl Media {
    fn apply(
        &mut self,
        update: media::Update,
        shown: Shown,
        cx: &mut Context<Island>,
    ) -> Option<Effect> {
        log(&format!("media {:?}", update.event));
        if let Some(floating) = &self.floating {
            let update = update.clone();
            (floating.player).update(cx, |player, cx| player.apply(update, cx));
        }
        let track = matches!(update.event, Event::Track(_) | Event::Gone);
        // Only the open notch shows the position; apps report it every few seconds.
        let drawn = match update.event {
            Event::Timeline(_) | Event::Sought(_) | Event::SeekRefused => shown.player,
            _ => shown.open,
        };
        if update.event.answers_seek() {
            self.seek.heard();
        }
        let mut changed = self.now.apply(update.event);
        if track {
            self.title_shown.set(None);
            changed |= self.art.is_some() || update.art.is_some();
            self.accent = update.art.as_ref().and_then(|a| a.accent);
            let art = update.art.map(|a| a.image);
            if let Some(old) = std::mem::replace(&mut self.art, art) {
                icon::forget(vec![old], cx);
            }
        }
        // What isn't drawn now is drawn from the new state when it next is.
        if changed && drawn {
            cx.notify();
        }
        Some(Effect::Refit)
    }

    /// Show the floating player, or put it away if it is out: the open notch's player button and the
    /// tray icon's menu. Whether it is out now.
    pub(crate) fn toggle_floating(&mut self, cx: &mut Context<Island>) -> bool {
        let Some(floating) = &self.floating else {
            return false;
        };
        (floating.player).update(cx, |player, cx| player.toggle(cx));
        floating.is_out()
    }

    /// The *Black notch* setting reaches the floating player's glass too.
    pub(crate) fn set_black(&mut self, black: bool, cx: &mut Context<Island>) {
        if let Some(floating) = &self.floating {
            (floating.player).update(cx, |player, cx| player.set_black(black, cx));
        }
    }

    /// The player: art, title and artist; the progress bar; the buttons. With nothing playing,
    /// the same, empty and greyed. A press on it that moves pulls it out of the notch. `badge`
    /// follows the title, as a kit's way into what plays; `output` stands by the float button.
    pub(crate) fn player(
        &self,
        shown: Shown,
        badge: Option<AnyElement>,
        output: Option<Stateful<Div>>,
        cx: &mut Context<Island>,
    ) -> impl IntoElement + use<> {
        let idle = Card {
            title: "Nothing playing",
            artist: Some("Play something and it shows here"),
            playing: false,
            controls: Controls::default(),
            source: None,
        };
        let card = self.now.card();
        let Card {
            title,
            artist,
            playing,
            controls,
            source,
        } = card.unwrap_or(idle);
        let modes = has_modes(controls);
        let buttons = transport(playing, controls, BUTTON, MODE_WIDTH)
            .into_iter()
            .map(|(button, enabled)| pressing(button, enabled, cx))
            .collect::<Vec<_>>();
        let progress = card.and(self.now.progress(Instant::now()));
        if playing && let Some(p) = progress.filter(|p| p.elapsed < p.length) {
            self.tick(p, cx);
        }
        self.scroll_title(cx);
        let island = cx.entity().downgrade();
        let line = timeline(
            progress,
            &self.seek,
            controls.seek,
            Under::Notch,
            move |touch, cx| {
                (island.update(cx, |island, cx| island.touch_seek(touch, cx))).ok();
            },
        );
        let header = div()
            .h(px(ART))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .child(picture(
                self.art.as_ref().filter(|_| card.is_some()),
                ART,
                10.0,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id("title")
                                    .min_w(px(0.0))
                                    .when(card.is_none(), |title| title.text_color(rgba(DIM)))
                                    .text_size(px(15.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .whitespace_nowrap()
                                    .overflow_x_scroll()
                                    .track_scroll(&self.title)
                                    // GPUI scrolls as far as its children's boxes reach, and a
                                    // block child is only as wide as the line: this one keeps
                                    // the text's width.
                                    .flex()
                                    .child(div().flex_none().child(title.to_owned())),
                            )
                            .children(badge),
                    )
                    .children(artist.map(|a| {
                        div()
                            .text_size(px(14.0))
                            .text_color(rgba(DIM))
                            .truncate()
                            .child(a.to_owned())
                    })),
            )
            .child(self.bars(22.0, 4.0, shown, cx));
        // Not read from the player's entity: reading it here would redraw the island whenever
        // the player draws.
        let floating = self.floating.as_ref().map(floating::Handle::is_out);
        div()
            .id("media-player")
            .w_full()
            .h(px(HEIGHT))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .px(px(PAD))
            .pt(px(14.0))
            .child(header)
            .child(line.mt(px(12.0)))
            .child(
                div()
                    .relative()
                    .mt(px(10.0))
                    .flex()
                    .flex_row()
                    .justify_center()
                    .gap(px(if modes { 6.0 } else { 14.0 }))
                    .children(buttons)
                    .children(source.map(|app| switch(app, modes, cx)))
                    .children(output.map(|button| {
                        div()
                            .absolute()
                            .top_0()
                            .right(px(BUTTON.1))
                            .w(px(OUTPUT_WIDTH))
                            .h(px(BUTTON.1))
                            .child(button)
                    }))
                    .children(floating.map(|out| pop_out(out, cx))),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|island, event: &MouseDownEvent, _window, cx| {
                    island.update_media(cx, |media, _, _| {
                        media.pull = Some(event.position);
                        None
                    });
                }),
            )
            .on_mouse_move(cx.listener(|island, event: &MouseMoveEvent, _window, cx| {
                island.update_media(cx, |media, _, cx| media.pulled(event, cx));
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|island, _: &MouseUpEvent, _window, _cx| {
                    island.media.pull = None;
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|island, _: &MouseUpEvent, _window, _cx| {
                    island.media.pull = None;
                }),
            )
    }

    /// The pointer touched the progress bar.
    pub(crate) fn touch_seek(&mut self, touch: Touch, cx: &mut Context<Island>) -> Option<Effect> {
        if let Some(to) = self.seek.touch(touch, self.now.progress(Instant::now())) {
            log(&format!("media seek {to:?}"));
            media::seek(to);
        }
        cx.notify();
        matches!(touch, Touch::Press(_)).then_some(Effect::Pressed)
    }

    /// The notch opened: a pointer that left the bar as it folded was never heard to.
    pub(crate) fn opened(&mut self) {
        self.seek = Seek::default();
    }

    /// The progress bar is held: the notch stays wherever the pointer goes.
    pub(crate) fn is_seeking(&self) -> bool {
        self.seek.is_held()
    }

    /// Advance the progress bar's own motion; true while it runs.
    pub(crate) fn step(&mut self, dt: f32, shown: Shown) -> bool {
        self.seek.step(dt, shown.player)
    }

    /// The left button is held on the player and has moved: far enough, the player comes out
    /// of the notch under the pointer and goes on with the drag.
    fn pulled(&mut self, event: &MouseMoveEvent, cx: &mut Context<Island>) -> Option<Effect> {
        if !event.dragging() {
            self.pull = None;
            return None;
        }
        let start = self.pull?;
        let (dx, dy) = (
            f32::from(event.position.x - start.x),
            f32::from(event.position.y - start.y),
        );
        if dx * dx + dy * dy < PULL * PULL {
            return None;
        }
        self.pull = None;
        let player = self.floating.as_ref()?.player.clone();
        log("media pulled out");
        player.update(cx, |player, cx| player.pull_out(cx));
        Some(Effect::PulledOut)
    }

    /// Redraw when the elapsed time next reads a new second, while the player is drawn. Nothing
    /// is booked otherwise, so a closed island costs nothing however long the song.
    fn tick(&self, progress: Progress, cx: &mut Context<Island>) {
        self.ticking
            .book(progress.until_next_second(), cx, |island, cx| {
                island.update_media(cx, |_, shown, cx| {
                    if shown.tray {
                        cx.notify();
                    }
                    None
                });
            });
    }

    /// Scroll a title too long for its line to where it is now, and book the next step. The
    /// overflow is the last layout's, so a new title starts moving a frame after it is drawn.
    fn scroll_title(&self, cx: &mut Context<Island>) {
        let now = Instant::now();
        let fresh = self.title_shown.get().is_none();
        let shown = *self.title_shown.get().get_or_insert(now);
        self.title_shown.set(Some(shown));
        let overflow = f32::from(self.title.max_offset().x);
        let next = match marquee::at(overflow, now - shown) {
            Some((x, next)) => {
                self.title.set_offset(point(px(-x), px(0.0)));
                next
            }
            None if fresh => marquee::FRAME,
            None => return,
        };
        self.scrolling.book(next, cx, |island, cx| {
            island.update_media(cx, |media, shown, cx| {
                if shown.player {
                    cx.notify();
                } else {
                    // Shown again, it starts from the beginning.
                    media.title_shown.set(None);
                }
                None
            });
        });
    }

    /// The peek's hint while something plays: the title with its art, and how many files
    /// (`count`) are on the ledge.
    pub(crate) fn peek_hint(
        &self,
        count: usize,
        shown: Shown,
        cx: &mut Context<Island>,
    ) -> Option<Div> {
        let title = self.now.hint()?;
        let hint = div()
            .w(px(crate::frame::PEEK.0))
            .flex_shrink_0()
            .px(px(14.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .text_xs()
            .children(art(self.art.as_ref(), PEEK_ART, 5.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .child(title.to_owned()),
            )
            .children((count > 0).then(|| div().text_color(rgba(DIM)).child(count.to_string())))
            .child(self.bars(14.0, 3.0, shown, cx));
        Some(hint)
    }

    /// Whether the level bars are on screen and moving: something plays and the peek or the
    /// player shows it.
    fn bars_live(&self, shown: Shown) -> bool {
        self.now.hint().is_some() && (shown.peek || shown.player)
    }

    /// The level bars, `height` tall, each `width` wide. While they are live each frame books
    /// the next; once they aren't, the meter is let go and nothing more is booked.
    fn bars(
        &self,
        height: f32,
        width: f32,
        shown: Shown,
        cx: &mut Context<Island>,
    ) -> impl IntoElement + use<> {
        if self.bars_live(shown) {
            self.metering.book(bars::FRAME, cx, |island, cx| {
                island.update_media(cx, |media, shown, cx| {
                    // A pause leaves the player on screen: its bars settle to dots.
                    if media.bars.frame(media.bars_live(shown)) && shown.open {
                        cx.notify();
                    }
                    None
                });
            });
        }
        self.bars.draw(height, width, self.accent)
    }
}
