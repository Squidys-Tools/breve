//! Lyrics, after Droppy's: the words of the song playing, from LRCLIB, line by line as it is
//! sung. They show on a card, in a pane beside the player that the badge after its title opens,
//! and, the line alone, in the peek. It hears every media event to keep its own copy of what plays,
//! looks a song up only while one of those is on screen, and books its next redraw for when the
//! next line starts. Words without times are spread over the track (`Sheet::spread`). The rules
//! are in `model::lyrics`; the look is in [`view`].

mod view;

use std::cell::Cell;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, Div, MouseButton, ScrollHandle, div, prelude::*, px};

use self::view::{Glide, Look, column, header, note};
use super::{Card, Effect, Kit, PeekLine, keep_press};
use crate::icons::Icon;
use crate::log::LogErr;
use crate::os::http::{self, Response};
use crate::{Island, log};
use model::lyrics::{self, HOST, LIMIT, Sheet, Song, Words};
use model::media::{Event, NowPlaying};

const WIDTH: f32 = 248.0;
/// The pane beside the player.
const PANE_WIDTH: f32 = 260.0;
/// Songs looked up, so going back to one doesn't ask again.
const REMEMBERED: usize = 16;
/// The line changes a hair after its stamp, so the timer never lands just short.
const LATE: Duration = Duration::from_millis(15);

/// What LRCLIB said about a song.
#[derive(Clone)]
enum Lookup {
    Found(Words),
    Missing,
    /// LRCLIB couldn't be reached: asked again the next time the Kits page shows.
    Failed,
}

#[derive(Default)]
pub struct State {
    now: NowPlaying,
    found: VecDeque<(Song, Lookup)>,
    /// A song is being looked up; one at a time.
    asking: Cell<bool>,
    /// When the booked redraw fires; a later booking for the same moment is skipped.
    next: Cell<Option<Instant>>,
    /// The card, the pane, the badge or the peek drew, so a seek or an answer must redraw.
    drawn: Cell<bool>,
    /// The pane beside the player is open.
    open: bool,
    /// When the line the column last drew gives way to the next: the frame that draws the next
    /// glides to it, from the places `lines` holds.
    turn: Cell<Option<Instant>>,
    lines: ScrollHandle,
    glide: Glide,
}

/// Where the words are drawn.
#[derive(Clone, Copy)]
enum Surface {
    Card,
    Pane,
}

/// The pane, as a card beside the player.
struct Pane<'a>(&'a State);

impl State {
    fn song(&self) -> Option<(Song, bool)> {
        let card = self.now.card()?;
        let song = Song {
            title: card.title.to_owned(),
            artist: card.artist.unwrap_or_default().to_owned(),
        };
        Some((song, card.playing))
    }

    fn lookup(&self, song: &Song) -> Option<Lookup> {
        (self.found.iter().find(|(s, _)| s == song)).map(|(_, lookup)| lookup.clone())
    }

    /// Ask LRCLIB on a thread of its own: each search blocks for a second or so.
    fn ask(&self, song: Song, cx: &mut Context<Island>) {
        self.asking.set(true);
        let length = self.now.progress(Instant::now()).map(|p| p.length);
        let (sender, receiver) = async_channel::bounded(1);
        let asked = song.clone();
        let spawned = std::thread::Builder::new()
            .name("breve-lyrics".into())
            .spawn(move || {
                sender.send_blocking(search(&asked, length)).log_err();
            });
        if let Err(err) = spawned {
            eprintln!("breve: no lyrics thread: {err}");
        }
        cx.spawn(async move |this, cx| {
            let lookup = receiver.recv().await.unwrap_or(Lookup::Failed);
            this.update(cx, |this, cx| {
                this.update_kit(cx, |lyrics: &mut State, visible, cx| {
                    lyrics.answered(song, lookup, visible, cx);
                    None
                });
            })
            .ok();
        })
        .detach();
    }

    fn answered(&mut self, song: Song, lookup: Lookup, visible: bool, cx: &mut Context<Island>) {
        log(&format!(
            "lyrics for {:?}: {}",
            song.title,
            match &lookup {
                Lookup::Found(Words::Synced(_)) => "synced",
                Lookup::Found(Words::Plain(_)) => "plain",
                Lookup::Found(Words::Instrumental) => "instrumental",
                Lookup::Missing => "none",
                Lookup::Failed => "failed",
            }
        ));
        self.asking.set(false);
        self.found.retain(|(s, _)| s != &song);
        self.found.push_front((song, lookup));
        self.found.truncate(REMEMBERED);
        if visible || self.drawn.get() {
            cx.notify();
        }
    }

    /// The badge was clicked: open the pane, or close it. Words that couldn't be fetched are
    /// asked for again.
    fn toggle(&mut self) -> Option<Effect> {
        self.open = !self.open;
        self.turn.set(None);
        self.glide.stop();
        if self.open {
            self.forget_failed();
        }
        Some(Effect::Refit)
    }

    fn forget_failed(&mut self) {
        self.found.retain(|(_, lookup)| match lookup {
            Lookup::Failed => false,
            Lookup::Found(_) | Lookup::Missing => true,
        });
    }

    /// Redraw when the next line starts, unless a redraw is booked for then already.
    fn book(&self, after: Duration, cx: &mut Context<Island>) {
        let at = Instant::now() + after + LATE;
        if self.next.get().is_some_and(|booked| booked <= at) {
            return;
        }
        self.next.set(Some(at));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(after + LATE).await;
            this.update(cx, |this, cx| {
                this.update_kit(cx, |lyrics: &mut State, _, cx| {
                    // The card or the peek booked it; once neither draws, nothing books again.
                    if lyrics.next.get() == Some(at) {
                        lyrics.next.set(None);
                        cx.notify();
                    }
                    None
                });
            })
            .ok();
        })
        .detach();
    }

    fn draw(&self, surface: Surface, visible: bool, cx: &mut Context<Island>) -> AnyElement {
        self.drawn.set(true);
        let look = match surface {
            Surface::Card => view::CARD,
            Surface::Pane => view::PANE,
        };
        let song = self.song();
        let frame = div()
            .size_full()
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, cx.listener(keep_press));
        let frame = match surface {
            Surface::Card => (frame.id("lyrics").py(px(4.0)).gap(px(6.0)))
                .child(header(song.as_ref().map(|(song, _)| song))),
            Surface::Pane => (frame.id("lyrics-pane").pt(px(12.0)).pb(px(10.0)))
                .pl(px(4.0))
                .pr(px(16.0)),
        };
        frame
            .child(self.words(song, look, visible, cx))
            .into_any_element()
    }

    /// The words of `song` at the point it has reached, or a note of why there are none.
    fn words(
        &self,
        song: Option<(Song, bool)>,
        look: Look,
        visible: bool,
        cx: &mut Context<Island>,
    ) -> Div {
        let Some((song, playing)) = song else {
            return note("Nothing playing", look);
        };
        let lookup = self.lookup(&song);
        if lookup.is_none() && visible && !self.asking.get() {
            self.ask(song, cx);
        }
        let (texts, current) = match lookup {
            None => return note("Looking for lyrics…", look),
            Some(Lookup::Missing) => return note("No lyrics found", look),
            Some(Lookup::Failed) => return note("Couldn't reach LRCLIB", look),
            Some(Lookup::Found(Words::Instrumental)) => return note("Instrumental", look),
            Some(Lookup::Found(Words::Synced(sheet))) => self.follow(&sheet, playing, visible, cx),
            Some(Lookup::Found(Words::Plain(words))) => match self.now.progress(Instant::now()) {
                Some(progress) => match Sheet::spread(&words, progress.length) {
                    Some(sheet) => self.follow(&sheet, playing, visible, cx),
                    None => return note("No lyrics found", look),
                },
                None => (words, Some(0)),
            },
        };
        column(&texts, current, look, &self.glide, &self.lines)
    }

    /// The sheet's lines and the one being sung, with a redraw booked for the next and the turn
    /// to it noted.
    fn follow(
        &self,
        sheet: &Sheet,
        playing: bool,
        visible: bool,
        cx: &mut Context<Island>,
    ) -> (Vec<String>, Option<usize>) {
        let progress = self.now.progress(Instant::now());
        let position = progress.map_or(Duration::ZERO, |p| p.elapsed);
        // Without a timeline, or past its end, the line never moves: nothing to wake for.
        let after = (progress.filter(|_| playing))
            .and_then(|p| Some((p, sheet.until_next(position)?)))
            .filter(|(p, after)| position + *after < p.length)
            .map(|(_, after)| after);
        self.turn.set(after.map(|after| Instant::now() + after));
        if visible && let Some(after) = after {
            self.book(after, cx);
        }
        let texts = sheet.lines().iter().map(|l| l.text.clone()).collect();
        (texts, sheet.current(position))
    }
}

impl Kit for State {
    fn shown(&mut self, _cx: &mut Context<Island>) {
        self.forget_failed();
    }

    /// The badge, once the song's words are found, or while the pane is open.
    fn badge(&self, cx: &mut Context<Island>) -> Option<AnyElement> {
        self.drawn.set(true);
        let Some((song, _)) = self.song() else {
            return self.open.then(|| view::badge(true, cx).into_any_element());
        };
        let lookup = self.lookup(&song);
        if lookup.is_none() && !self.asking.get() {
            self.ask(song, cx);
        }
        let words = match lookup {
            Some(Lookup::Found(Words::Synced(_) | Words::Plain(_))) => true,
            Some(Lookup::Found(Words::Instrumental) | Lookup::Missing | Lookup::Failed) | None => {
                false
            }
        };
        (words || self.open).then(|| view::badge(self.open, cx).into_any_element())
    }

    fn pane(&self) -> Option<Box<dyn Card + '_>> {
        self.open.then(|| Box::new(Pane(self)) as Box<dyn Card>)
    }

    /// Any redraw can be the first to show the next line (the player's bars redraw often), so
    /// the glide starts on the frame that crosses the turn, measured from the frame before. Each
    /// frame that draws the column notes the turn again, so one off screen never glides.
    fn step(&mut self, dt: f32) -> bool {
        if self.turn.take().is_some_and(|turn| Instant::now() >= turn)
            && let Some(sung) = self.lines.bounds_for_item(1)
            && let Some(next) = self.lines.bounds_for_item(2)
        {
            self.glide.start(f32::from(next.top() - sung.top()));
        }
        self.glide.step(dt)
    }

    /// The line being sung, while a song with timed words plays.
    fn peek(&self, cx: &mut Context<Island>) -> Option<PeekLine> {
        let (song, playing) = self.song()?;
        if !playing {
            return None;
        }
        let Some(lookup) = self.lookup(&song) else {
            if !self.asking.get() {
                self.ask(song, cx);
            }
            return None;
        };
        let Lookup::Found(Words::Synced(sheet)) = lookup else {
            return None;
        };
        let progress = self.now.progress(Instant::now())?;
        let position = progress.elapsed;
        if let Some(after) = sheet.until_next(position)
            && position + after < progress.length
        {
            self.book(after, cx);
        }
        let text = sheet
            .lines()
            .get(sheet.current(position)?)?
            .text
            .trim()
            .to_owned();
        self.drawn.set(true);
        (!text.is_empty()).then_some(PeekLine {
            icon: Icon::Music,
            color: 0xffffff,
            text,
            detail: None,
        })
    }

    fn switched_off(&mut self, _cx: &mut Context<Island>) {
        self.found.clear();
        self.next.set(None);
        self.drawn.set(false);
        self.open = false;
        self.turn.set(None);
        self.glide.stop();
    }

    fn media(&mut self, event: &Event, visible: bool, cx: &mut Context<Island>) {
        let seek = match event {
            Event::Timeline(_) | Event::Playback { .. } | Event::Sought(_) | Event::SeekRefused => {
                true
            }
            Event::Gone | Event::Track(_) | Event::Source(_) => false,
        };
        let changed = self.now.apply(event.clone());
        if changed || seek {
            // Where the next line starts may have moved, and the column jumps there. A booking
            // means the words are on screen; the last line books nothing, so drawing is tracked too.
            self.turn.set(None);
            self.glide.stop();
            let booked = self.next.take().is_some();
            if self.drawn.take() || booked || visible {
                cx.notify();
            }
        }
    }

    fn card(&self) -> Option<&dyn Card> {
        Some(self)
    }
}

impl Card for State {
    fn width(&self) -> f32 {
        WIDTH
    }

    fn render(&self, visible: bool, cx: &mut Context<Island>) -> AnyElement {
        self.draw(Surface::Card, visible, cx)
    }
}

impl Card for Pane<'_> {
    fn width(&self) -> f32 {
        PANE_WIDTH
    }

    fn render(&self, visible: bool, cx: &mut Context<Island>) -> AnyElement {
        self.0.draw(Surface::Pane, visible, cx)
    }
}

/// Every search in turn until one finds words. A failed request is told apart from no words, so
/// it can be asked again.
fn search(song: &Song, length: Option<Duration>) -> Lookup {
    let mut failed = false;
    for path in lyrics::searches(song) {
        match http::get(HOST, &path, LIMIT) {
            Response::Body(body) => {
                if let Some(words) = lyrics::choose(&body, length) {
                    return Lookup::Found(words);
                }
            }
            Response::Redirect(_) | Response::Missing => {}
            Response::Failed => failed = true,
        }
    }
    if failed {
        Lookup::Failed
    } else {
        Lookup::Missing
    }
}
