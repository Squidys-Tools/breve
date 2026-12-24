//! The lyrics kit's rules: asking LRCLIB for a song's words, choosing among its answers,
//! reading an LRC sheet, and which line is sung at a moment. Nothing here ticks: the card asks
//! for the line at the position it draws, and when the next one starts.

use std::time::Duration;

use serde::Deserialize;

use crate::headset::percent_encode;

pub const HOST: &str = "lrclib.net";
/// A search answers with up to 20 songs' full words; a few hundred KB at most.
pub const LIMIT: usize = 2 * 1024 * 1024;
/// A sheet's lines are cut here, so an app's runaway string is never shaped.
const MAX_LINE: usize = 200;
/// An answer whose length is this far off the playing track's is another recording.
const SAME_LENGTH: f64 = 8.0;

/// What a song is looked up by.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Song {
    pub title: String,
    pub artist: String,
}

/// The searches to try for `song`, best first: as the app gives it, then with the title's
/// decorations taken off, then a video title's "Artist - Title" split apart.
pub fn searches(song: &Song) -> Vec<String> {
    let mut tries = Vec::new();
    let mut push = |title: &str, artist: &str| {
        let title = title.trim();
        if title.is_empty() {
            return;
        }
        let mut path = format!("/api/search?track_name={}", percent_encode(title));
        if !artist.trim().is_empty() {
            path += &format!("&artist_name={}", percent_encode(artist.trim()));
        }
        if !tries.contains(&path) {
            tries.push(path);
        }
    };
    push(&song.title, &song.artist);
    let bare = bare_title(&song.title);
    push(&bare, &bare_artist(&song.artist));
    if let Some((artist, title)) = bare.split_once(" - ") {
        push(&bare_title(title), artist);
    }
    tries
}

/// A title without what players and video sites add to it: "(Official Video)", "[Lyrics]",
/// "- Remastered 2011", "feat. …".
fn bare_title(title: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for c in title.chars() {
        match c {
            '(' | '[' | '【' => depth += 1,
            ')' | ']' | '】' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let lower = out.to_lowercase();
    let cut = [
        " - remaster",
        " - live",
        " - radio edit",
        " - single version",
        " feat.",
        " ft.",
    ]
    .iter()
    .filter_map(|tail| lower.find(tail))
    .min();
    if let Some(cut) = cut {
        out.truncate(cut);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// An artist without a channel's decorations: "ArtistVEVO", "Artist - Topic".
fn bare_artist(artist: &str) -> String {
    let artist = artist.trim();
    let artist = artist.strip_suffix(" - Topic").unwrap_or(artist);
    let artist = artist.strip_suffix("VEVO").unwrap_or(artist);
    artist.trim().to_string()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    instrumental: bool,
    #[serde(default)]
    plain_lyrics: Option<String>,
    #[serde(default)]
    synced_lyrics: Option<String>,
}

/// A song's words as the card shows them.
#[derive(Clone, Debug, PartialEq)]
pub enum Words {
    /// Each line with when it starts, in order.
    Synced(Sheet),
    /// Words without times.
    Plain(Vec<String>),
    Instrumental,
}

/// Read a search's answer and pick the best record for a track `length` long (when the app
/// says): synced beats plain, and among those the nearest length wins. None: nothing usable.
pub fn choose(body: &[u8], length: Option<Duration>) -> Option<Words> {
    let records: Vec<Record> = serde_json::from_slice(body).ok()?;
    let length = length.map(|l| l.as_secs_f64());
    let off = |record: &Record| match (record.duration, length) {
        (Some(d), Some(l)) => (d - l).abs(),
        _ => 0.0,
    };
    let fits = |record: &&Record| off(record) <= SAME_LENGTH;
    let nearest = |a: &&Record, b: &&Record| off(a).total_cmp(&off(b));
    let synced = (records.iter().filter(fits))
        .filter_map(|r| Some((r, Sheet::parse(r.synced_lyrics.as_deref()?)?)))
        .min_by(|(a, _), (b, _)| nearest(a, b));
    if let Some((_, sheet)) = synced {
        return Some(Words::Synced(sheet));
    }
    let best = records.iter().filter(fits).min_by(nearest)?;
    if best.instrumental {
        return Some(Words::Instrumental);
    }
    let plain: Vec<String> = (best.plain_lyrics.as_deref()?.lines())
        .map(|line| clip(line.trim()))
        .collect();
    (plain.iter().any(|line| !line.is_empty())).then_some(Words::Plain(plain))
}

fn clip(line: &str) -> String {
    match line.char_indices().nth(MAX_LINE) {
        Some((cut, _)) => format!("{}…", &line[..cut]),
        None => line.to_string(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub at: Duration,
    /// Empty for a pause between verses.
    pub text: String,
}

/// An LRC sheet's lines, in time order.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet(Vec<Line>);

impl Sheet {
    /// Read LRC: `[mm:ss.xx] words`, a line may carry several stamps. Tag lines (`[ar:…]`)
    /// and lines without a stamp are skipped. None when no line has a time.
    pub fn parse(lrc: &str) -> Option<Sheet> {
        let mut lines = Vec::new();
        for raw in lrc.lines() {
            let mut rest = raw.trim();
            let mut stamps = Vec::new();
            while let Some(inner) = rest.strip_prefix('[')
                && let Some((tag, after)) = inner.split_once(']')
            {
                match stamp(tag) {
                    Some(at) => stamps.push(at),
                    None => break,
                }
                rest = after;
            }
            let text = clip(rest.trim());
            lines.extend(stamps.into_iter().map(|at| Line {
                at,
                text: text.clone(),
            }));
        }
        lines.sort_by_key(|line| line.at);
        (!lines.is_empty()).then_some(Sheet(lines))
    }

    /// Words without times laid evenly over a track `length` long, so the card can still follow
    /// along: a guess, but one that keeps the right verse near.
    pub fn spread(words: &[String], length: Duration) -> Option<Sheet> {
        let count = u32::try_from(words.len()).ok().filter(|n| *n > 0)?;
        let step = length / count;
        let lines = (words.iter().zip(0..))
            .map(|(text, at)| Line {
                at: step * at,
                text: text.clone(),
            })
            .collect();
        Some(Sheet(lines))
    }

    pub fn lines(&self) -> &[Line] {
        &self.0
    }

    /// The line sung at `position`: the last that has started. None before the first.
    pub fn current(&self, position: Duration) -> Option<usize> {
        self.0
            .partition_point(|line| line.at <= position)
            .checked_sub(1)
    }

    /// How long from `position` until the next line starts.
    pub fn until_next(&self, position: Duration) -> Option<Duration> {
        let next = self.0.partition_point(|line| line.at <= position);
        Some(self.0.get(next)?.at - position)
    }
}

/// `mm:ss`, `mm:ss.xx` or `mm:ss.xxx`.
fn stamp(tag: &str) -> Option<Duration> {
    let (minutes, seconds) = tag.split_once(':')?;
    let minutes: u64 = minutes.trim().parse().ok()?;
    let seconds: f64 = seconds.trim().parse().ok()?;
    Duration::from_secs(minutes.checked_mul(60)?)
        .checked_add(Duration::try_from_secs_f64(seconds).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, artist: &str) -> Song {
        Song {
            title: title.into(),
            artist: artist.into(),
        }
    }

    #[test]
    fn searches_strip_what_players_add_and_split_video_titles() {
        assert_eq!(
            searches(&song("Blinding Lights", "The Weeknd")),
            ["/api/search?track_name=Blinding%20Lights&artist_name=The%20Weeknd"]
        );
        let video = searches(&song(
            "The Weeknd - Blinding Lights (Official Video)",
            "TheWeekndVEVO",
        ));
        assert_eq!(
            video,
            [
                "/api/search?track_name=The%20Weeknd%20-%20Blinding%20Lights%20%28Official%20Video%29&artist_name=TheWeekndVEVO",
                "/api/search?track_name=The%20Weeknd%20-%20Blinding%20Lights&artist_name=TheWeeknd",
                "/api/search?track_name=Blinding%20Lights&artist_name=The%20Weeknd",
            ]
        );
        assert_eq!(
            bare_title("Here Comes the Sun - Remastered 2009"),
            "Here Comes the Sun"
        );
        assert_eq!(bare_title("Song feat. Someone [Lyrics]"), "Song");
        assert!(searches(&song(" ", "x")).is_empty());
    }

    #[test]
    fn a_sheet_reads_stamps_and_skips_tags() {
        let sheet = Sheet::parse(
            "[ar:Someone]\n[00:01.50] First\n[00:04.00][01:00.25]Chorus\n[00:06.123]\nno stamp\n",
        )
        .unwrap();
        let lines: Vec<_> = sheet
            .lines()
            .iter()
            .map(|l| (l.at, l.text.as_str()))
            .collect();
        assert_eq!(
            lines,
            [
                (Duration::from_millis(1500), "First"),
                (Duration::from_millis(4000), "Chorus"),
                (Duration::from_millis(6123), ""),
                (Duration::from_millis(60250), "Chorus"),
            ]
        );
        assert!(Sheet::parse("[ar:x]\nplain words").is_none());
    }

    #[test]
    fn a_stamp_past_any_clock_is_skipped() {
        let sheet = Sheet::parse("[00:1e30]x\n[18446744073709551615:01]y\n[00:01.00]z").unwrap();
        assert_eq!(sheet.lines().len(), 1);
        assert_eq!(sheet.lines()[0].text, "z");
    }

    #[test]
    fn the_current_line_and_the_wait_for_the_next() {
        let sheet = Sheet::parse("[00:02.00]a\n[00:05.00]b\n[00:09.00]c").unwrap();
        let at = |ms| Duration::from_millis(ms);
        assert_eq!(sheet.current(at(1000)), None);
        assert_eq!(sheet.until_next(at(1000)), Some(at(1000)));
        assert_eq!(
            sheet.current(at(2000)),
            Some(0),
            "a line starts on its stamp"
        );
        assert_eq!(sheet.current(at(8999)), Some(1));
        assert_eq!(sheet.until_next(at(8999)), Some(at(1)));
        assert_eq!(sheet.current(at(60_000)), Some(2));
        assert_eq!(sheet.until_next(at(60_000)), None, "the last line holds");

        let words = ["a".to_string(), "b".into(), "c".into(), "d".into()];
        let spread = Sheet::spread(&words, Duration::from_secs(200)).unwrap();
        assert_eq!(spread.current(at(99_000)), Some(1));
        assert_eq!(spread.current(at(100_000)), Some(2));
        assert!(Sheet::spread(&[], Duration::from_secs(200)).is_none());
    }

    #[test]
    fn choosing_prefers_synced_words_of_the_same_length() {
        let body = br#"[
            {"duration": 300.0, "instrumental": false, "plainLyrics": "far", "syncedLyrics": "[00:01.00]far"},
            {"duration": 201.0, "instrumental": false, "plainLyrics": "near plain", "syncedLyrics": null},
            {"duration": 203.0, "instrumental": false, "plainLyrics": "x", "syncedLyrics": "[00:01.00]near"}
        ]"#;
        let length = Some(Duration::from_secs(200));
        let Some(Words::Synced(sheet)) = choose(body, length) else {
            panic!("synced words");
        };
        assert_eq!(sheet.lines()[0].text, "near");
        let plain = br#"[{"duration": 200.0, "plainLyrics": "one\n\ntwo"}]"#;
        assert_eq!(
            choose(plain, length),
            Some(Words::Plain(vec!["one".into(), "".into(), "two".into()]))
        );
        let instrumental = br#"[{"duration": 200.0, "instrumental": true}]"#;
        assert_eq!(choose(instrumental, length), Some(Words::Instrumental));
        assert_eq!(choose(b"[]", length), None);
        assert_eq!(
            choose(body, Some(Duration::from_secs(30))),
            None,
            "another recording"
        );
        assert!(choose(b"<html>", length).is_none());
    }
}
