//! The notifications kit's rules: Windows' notification list as the card keeps it, which
//! ones just arrived (and so pass through the notch), and how old each reads.

use std::collections::HashSet;

/// The card keeps this many, newest first.
pub const KEPT: usize = 30;
/// One arriving older than this (a list read late) is listed but doesn't pass through the notch.
const FRESH_SECS: i64 = 60;
/// 100 ns ticks in a second, the unit Windows dates notifications in.
const TICKS: i64 = 10_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// Windows' id for it, unique while it is in the Action Center.
    pub id: u32,
    /// The app's AppUserModelID, which opens it and finds its icon.
    pub app_id: String,
    pub app: String,
    pub title: String,
    pub body: String,
    /// When it was raised, in 100 ns ticks since 1601 (a `FILETIME`).
    pub at: i64,
}

impl Notice {
    /// A notice from a toast's text elements: the first is its title, the rest its body. None
    /// for a toast with no text at all.
    pub fn new(id: u32, app_id: String, app: String, texts: &[String], at: i64) -> Option<Self> {
        let mut texts = texts.iter().map(|t| one_line(t)).filter(|t| !t.is_empty());
        let title = texts.next()?;
        let body = texts.collect::<Vec<_>>().join(" ");
        Some(Notice {
            id,
            app_id,
            app: one_line(&app),
            title,
            body,
            at,
        })
    }
}

fn one_line(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(300) {
        Some((cut, _)) => format!("{}…", &line[..cut]),
        None => line,
    }
}

/// The notifications the card lists, newest first, and every id ever seen, so one that comes
/// back after a re-read isn't new again.
#[derive(Debug, Default)]
pub struct Inbox {
    list: Vec<Notice>,
    seen: HashSet<u32>,
    /// The first read only fills the list: what was there before breve looked isn't arriving.
    read_once: bool,
}

impl Inbox {
    /// Take Windows' list as read at `now` (ticks since 1601). Returns those that just arrived,
    /// newest first, and whether the list changed.
    pub fn replace(&mut self, mut list: Vec<Notice>, now: i64) -> (Vec<Notice>, bool) {
        list.sort_by(|a, b| b.at.cmp(&a.at).then(b.id.cmp(&a.id)));
        list.truncate(KEPT);
        let arrived: Vec<Notice> = match self.read_once {
            true => (list.iter())
                .filter(|n| !self.seen.contains(&n.id) && now - n.at <= FRESH_SECS * TICKS)
                .cloned()
                .collect(),
            false => Vec::new(),
        };
        self.read_once = true;
        self.seen.extend(list.iter().map(|n| n.id));
        let changed = self.list != list;
        self.list = list;
        (arrived, changed)
    }

    /// Dismissed from the card: gone from the list at once, before Windows' next read.
    pub fn remove(&mut self, id: u32) -> bool {
        let before = self.list.len();
        self.list.retain(|n| n.id != id);
        self.list.len() != before
    }

    pub fn clear(&mut self) {
        self.list.clear();
    }

    pub fn list(&self) -> &[Notice] {
        &self.list
    }
}

/// A freedesktop notification's body as plain text: its markup (`<b>`, `<a href>`, `<img>`) is
/// dropped and the five XML entities are read.
pub fn plain_text(markup: &str) -> String {
    let mut text = String::with_capacity(markup.len());
    let mut rest = markup;
    while let Some(open) = rest.find('<') {
        text.push_str(&rest[..open]);
        match rest[open..].find('>') {
            Some(close) => rest = &rest[open + close + 1..],
            None => {
                rest = &rest[open..];
                break;
            }
        }
    }
    text.push_str(rest);
    [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&apos;", "'"),
        ("&amp;", "&"),
    ]
    .into_iter()
    .fold(text, |text, (entity, plain)| text.replace(entity, plain))
}

/// Do not disturb is on, read from Windows 11's quiet-hours setting: a CloudStore blob naming
/// the active profile in UTF-16 at any byte offset, `Microsoft.QuietHoursProfile.Unrestricted`
/// while it is off.
pub fn do_not_disturb(blob: &[u8]) -> bool {
    let profile: Vec<u8> = "Microsoft.QuietHoursProfile."
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let Some(at) = blob
        .windows(profile.len())
        .position(|bytes| bytes == profile)
    else {
        return false;
    };
    let name: String = blob[at + profile.len()..]
        .as_chunks::<2>()
        .0
        .iter()
        .map_while(|&[byte, high]| {
            (high == 0 && byte.is_ascii_alphanumeric()).then_some(char::from(byte))
        })
        .collect();
    !name.is_empty() && name != "Unrestricted"
}

/// How long ago `at` was, as the card says it: `now`, `5m`, `3h`, `2d`.
pub fn ago(at: i64, now: i64) -> String {
    let secs = (now - at).max(0) / TICKS;
    match secs {
        0..60 => "now".into(),
        60..3600 => format!("{}m", secs / 60),
        3600..86_400 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(id: u32, at_secs: i64) -> Notice {
        let texts = [format!("title {id}"), "body".into()];
        Notice::new(id, "app".into(), "App".into(), &texts, at_secs * TICKS).unwrap()
    }

    #[test]
    fn only_new_fresh_notices_arrive_after_the_first_read() {
        let mut inbox = Inbox::default();
        let (arrived, changed) = inbox.replace(vec![notice(1, 100), notice(2, 200)], 200 * TICKS);
        assert!(arrived.is_empty(), "the first read only fills the list");
        assert!(changed);
        assert_eq!(inbox.list()[0].id, 2, "newest first");

        let (arrived, _) = inbox.replace(
            vec![
                notice(1, 100),
                notice(2, 200),
                notice(3, 300),
                notice(4, 10),
            ],
            310 * TICKS,
        );
        assert_eq!(
            arrived.iter().map(|n| n.id).collect::<Vec<_>>(),
            [3],
            "a stale one is listed, not shown"
        );
        assert_eq!(inbox.list().len(), 4);

        assert!(inbox.remove(3));
        let (arrived, changed) = inbox.replace(vec![notice(3, 300)], 320 * TICKS);
        assert!(arrived.is_empty(), "seen before");
        assert!(changed);
        let (_, changed) = inbox.replace(vec![notice(3, 300)], 330 * TICKS);
        assert!(!changed);
    }

    #[test]
    fn a_notice_takes_its_title_and_body_from_the_texts() {
        let texts = [
            "".into(),
            "  Hello\n there ".into(),
            "line one".into(),
            "two".into(),
        ];
        let n = Notice::new(7, "id".into(), "App".into(), &texts, 0).unwrap();
        assert_eq!(
            (n.title.as_str(), n.body.as_str()),
            ("Hello there", "line one two")
        );
        assert!(Notice::new(7, "id".into(), "App".into(), &[], 0).is_none());
    }

    #[test]
    fn do_not_disturb_is_any_profile_but_unrestricted() {
        // A header of odd length, as Windows writes it: the name isn't aligned to two bytes.
        let blob = |profile: &str| -> Vec<u8> {
            let text = format!("Microsoft.QuietHoursProfile.{profile}\u{28ca}");
            let mut blob = vec![
                0x43, 0x42, 0x01, 0x00, 0x0a, 0x02, 0x01, 0x00, 0x2a, 0x06, 0x9b, 0xd7, 0xc1, 0xd8,
                0x06,
            ];
            blob.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
            blob
        };
        assert!(do_not_disturb(&blob("PriorityOnly")));
        assert!(do_not_disturb(&blob("AlarmsOnly")));
        assert!(!do_not_disturb(&blob("Unrestricted")));
        assert!(!do_not_disturb(&[0x43, 0x42, 0x01]), "unreadable: not on");
    }

    #[test]
    fn ages_read_short() {
        let now = 10_000_000 * TICKS;
        assert_eq!(ago(now - 5 * TICKS, now), "now");
        assert_eq!(ago(now - 300 * TICKS, now), "5m");
        assert_eq!(ago(now - 7200 * TICKS, now), "2h");
        assert_eq!(ago(now - 3 * 86_400 * TICKS, now), "3d");
        assert_eq!(ago(now + TICKS, now), "now", "a clock a little ahead");
    }

    #[test]
    fn plain_text_drops_markup_and_reads_entities() {
        assert_eq!(
            plain_text("<b>Ana</b> sent <a href=\"x\">a link</a> &amp; a &lt;3"),
            "Ana sent a link & a <3"
        );
        assert_eq!(plain_text("2 < 3 and no tag"), "2 < 3 and no tag");
        assert_eq!(plain_text("&amp;lt;"), "&lt;");
    }
}
