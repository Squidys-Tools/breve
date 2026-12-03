//! The lyrics card, after Droppy's: the line being sung, with the one before and the one after,
//! from LRCLIB; the line alone is the peek's while a song plays. It hears every media event to keep
//! its own copy of what plays, looks a song up only while its card or the peek is on screen, and
//! books its next redraw for when the next line starts. Words without times are spread over the track (`Sheet::spread`). The rules are in
//! `model::lyrics`.

use std::cell::Cell;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, Div, FontWeight, Hsla, MouseButton, div, prelude::*, px, rgba};

use super::{Card, Droplet, Glance, keep_press};
use crate::icons::{self, Icon};
use crate::log::LogErr;
use crate::win32::http::{self, Response};
use crate::{Island, log};
use model::lyrics::{self, HOST, LIMIT, Sheet, Song, Words};
use model::media::{Event, NowPlaying};

const WIDTH: f32 = 248.0;
const TEXT: u32 = 0xffffffff;
const DIM: u32 = 0xffffff73;
const FAINT: u32 = 0xffffff4d;
/// Songs looked up, so going back to one doesn't ask again.
const REMEMBERED: usize = 16;
/// The line changes a hair after its stamp, so the timer never lands just short.
const LATE: Duration = Duration::from_millis(15);

/// What LRCLIB said about a song.
#[derive(Clone)]
enum Lookup {
    Found(Words),
    Missing,
    /// LRCLIB couldn't be reached: asked again the next time the Widgets page shows.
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
    /// The peek showed a line, which a seek must redraw.
    peeked: Cell<bool>,
}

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
            .name("topsy-lyrics".into())
            .spawn(move || {
                sender.send_blocking(search(&asked, length)).log_err();
            });
        if let Err(err) = spawned {
            eprintln!("topsy: no lyrics thread: {err}");
        }
        cx.spawn(async move |this, cx| {
            let lookup = receiver.recv().await.unwrap_or(Lookup::Failed);
            this.update(cx, |this, cx| {
                this.update_droplet(cx, |lyrics: &mut State, visible, cx| {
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
        if visible {
            cx.notify();
        }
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
                this.update_droplet(cx, |lyrics: &mut State, _, cx| {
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

    fn draw(&self, visible: bool, cx: &mut Context<Island>) -> AnyElement {
        let card = div()
            .id("lyrics")
            .size_full()
            .py(px(4.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .on_mouse_down(MouseButton::Left, cx.listener(keep_press));
        let Some((song, playing)) = self.song() else {
            return card
                .child(header(None))
                .child(note("Nothing playing"))
                .into_any_element();
        };
        let card = card.child(header(Some(&song)));
        let lookup = self.lookup(&song);
        if lookup.is_none() && visible && !self.asking.get() {
            self.ask(song, cx);
        }
        let progress = self.now.progress(Instant::now());
        let sheet = match lookup {
            None => return card.child(note("Looking for lyrics…")).into_any_element(),
            Some(Lookup::Missing) => return card.child(note("No lyrics found")).into_any_element(),
            Some(Lookup::Failed) => {
                return card.child(note("Couldn't reach LRCLIB")).into_any_element();
            }
            Some(Lookup::Found(Words::Instrumental)) => {
                return card.child(note("Instrumental")).into_any_element();
            }
            Some(Lookup::Found(Words::Synced(sheet))) => Some(sheet),
            Some(Lookup::Found(Words::Plain(words))) => match progress {
                Some(progress) => Sheet::spread(&words, progress.length),
                None => return card.child(verse(Some(0), &words)).into_any_element(),
            },
        };
        let Some(sheet) = sheet else {
            return card.child(note("No lyrics found")).into_any_element();
        };
        let position = progress.map_or(Duration::ZERO, |p| p.elapsed);
        // Without a timeline, or past its end, the line never moves: nothing to wake for.
        if visible
            && playing
            && let Some(progress) = progress
            && let Some(after) = sheet.until_next(position)
            && position + after < progress.length
        {
            self.book(after, cx);
        }
        let texts: Vec<String> = sheet.lines().iter().map(|l| l.text.clone()).collect();
        let current = sheet.current(position);
        card.child(verse(current, &texts)).into_any_element()
    }
}

impl Droplet for State {
    fn shown(&mut self, _cx: &mut Context<Island>) {
        self.found.retain(|(_, lookup)| match lookup {
            Lookup::Failed => false,
            Lookup::Found(_) | Lookup::Missing => true,
        });
    }

    /// The line being sung, while a song with timed words plays.
    fn peek(&self, cx: &mut Context<Island>) -> Option<Glance> {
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
        self.peeked.set(!text.is_empty());
        (!text.is_empty()).then_some(Glance {
            icon: Icon::Music,
            color: 0xffffff,
            text,
            detail: None,
        })
    }

    fn switched_off(&mut self, _cx: &mut Context<Island>) {
        self.found.clear();
        self.next.set(None);
        self.peeked.set(false);
    }

    fn media(&mut self, event: &Event, visible: bool, cx: &mut Context<Island>) {
        let seek = match event {
            Event::Timeline(_) | Event::Playback { .. } => true,
            Event::Gone | Event::Track(_) | Event::Source(_) => false,
        };
        let changed = self.now.apply(event.clone());
        if changed || seek {
            // Where the next line starts may have moved. A booking or a line in the peek means the
            // words are on screen; the last line books nothing, so the peek is tracked on its own.
            let booked = self.next.take().is_some();
            if self.peeked.take() || booked || visible {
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
        self.draw(visible, cx)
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

/// The note, the song's title and artist.
fn header(song: Option<&Song>) -> Div {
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

fn note(text: &'static str) -> Div {
    div()
        .flex_1()
        .flex()
        .items_center()
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgba(FAINT))
        .child(text)
}

/// The line before `current`, `current` large, and the one after. Before the first line, a rest
/// shows with the first line next; a pause between verses reads as a rest too.
fn verse(current: Option<usize>, texts: &[String]) -> Div {
    let text = |at: Option<usize>| {
        let line = at.and_then(|at| texts.get(at)).map(String::as_str);
        match line {
            Some("") => "♪".to_string(),
            Some(line) => line.to_string(),
            None => String::new(),
        }
    };
    let (before, now, after) = match current {
        Some(at) => (at.checked_sub(1), text(Some(at)), Some(at + 1)),
        None => (None, "♪".into(), Some(0)),
    };
    div()
        .flex_1()
        .min_h(px(0.0))
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(3.0))
        .child(side(text(before), rgba(FAINT)))
        .child(
            div()
                .text_size(px(14.0))
                .line_height(px(17.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgba(TEXT))
                .line_clamp(2)
                .text_ellipsis()
                .child(now),
        )
        .child(side(text(after), rgba(DIM)))
}

fn side(text: String, color: impl Into<Hsla>) -> Div {
    div()
        .h(px(13.0))
        .text_size(px(11.0))
        .line_height(px(13.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .truncate()
        .child(text)
}
