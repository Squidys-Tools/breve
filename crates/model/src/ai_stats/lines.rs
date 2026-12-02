//! Reading one transcript line: Claude Code's replies and Codex's turn contexts and token
//! counts, as JSON, into what the ledger counts.

use std::hash::{DefaultHasher, Hash, Hasher};

use serde::Deserialize;

use super::{DAY, Limit, Transcript, Usage};

/// A line's worth.
pub(super) struct Read {
    /// Unix seconds.
    pub(super) at: i64,
    pub(super) turn: Option<Turn>,
    pub(super) limits: Option<Vec<Limit>>,
}

pub(super) struct Turn {
    /// The reply's id, for replies Claude splits across lines.
    pub(super) key: Option<u64>,
    pub(super) model: Option<String>,
    pub(super) usage: Usage,
}

#[derive(Deserialize)]
struct ClaudeLine {
    timestamp: Option<String>,
    message: Option<ClaudeMessage>,
}

#[derive(Deserialize)]
struct ClaudeMessage {
    id: Option<String>,
    model: Option<String>,
    usage: Option<ClaudeUsage>,
}

#[derive(Deserialize)]
struct ClaudeUsage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_creation_input_tokens: u64,
    #[serde(default)]
    cache_read_input_tokens: u64,
    cache_creation: Option<CacheCreation>,
}

#[derive(Deserialize)]
struct CacheCreation {
    #[serde(default)]
    ephemeral_5m_input_tokens: u64,
    #[serde(default)]
    ephemeral_1h_input_tokens: u64,
}

/// A Claude Code line: only a reply's carries usage.
pub(super) fn claude(line: &str) -> Option<Read> {
    if !line.contains("\"usage\"") {
        return None;
    }
    let line: ClaudeLine = serde_json::from_str(line).ok()?;
    let at = unix(line.timestamp.as_deref()?)?;
    let message = line.message?;
    let usage = message.usage?;
    let (write_5m, write_1h) = match usage.cache_creation {
        Some(split) => (
            split.ephemeral_5m_input_tokens,
            split.ephemeral_1h_input_tokens,
        ),
        None => (usage.cache_creation_input_tokens, 0),
    };
    let usage = Usage {
        input: usage.input_tokens,
        output: usage.output_tokens,
        cache_write_5m: write_5m,
        cache_write_1h: write_1h,
        cache_read: usage.cache_read_input_tokens,
    };
    let key = message.id.map(|id| {
        let mut hasher = DefaultHasher::new();
        id.hash(&mut hasher);
        hasher.finish()
    });
    // Claude Code writes its own notes as replies from a "<synthetic>" model with no tokens.
    let turn = (usage.total() > 0).then_some(Turn {
        key,
        model: message.model,
        usage,
    });
    Some(Read {
        at,
        turn,
        limits: None,
    })
}

#[derive(Deserialize)]
struct CodexLine {
    timestamp: Option<String>,
    payload: Option<CodexPayload>,
}

#[derive(Deserialize)]
struct CodexPayload {
    #[serde(rename = "type")]
    kind: Option<String>,
    model: Option<String>,
    info: Option<CodexInfo>,
    rate_limits: Option<CodexLimits>,
}

#[derive(Deserialize)]
struct CodexInfo {
    total_token_usage: Option<CodexUsage>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub(super) struct CodexUsage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    cached_input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
}

#[derive(Deserialize)]
struct CodexLimits {
    primary: Option<CodexLimit>,
    secondary: Option<CodexLimit>,
}

#[derive(Deserialize)]
struct CodexLimit {
    used_percent: f32,
    window_minutes: u32,
    resets_at: Option<i64>,
}

/// A Codex line: its turn context names the model, its token counts carry the session's running
/// total and the plan's limits. Codex repeats a count when only the limits moved, so a turn is
/// what the total grew by.
pub(super) fn codex(transcript: &mut Transcript, line: &str) -> Option<Read> {
    let context = line.contains("\"turn_context\"");
    if !context && !line.contains("\"token_count\"") {
        return None;
    }
    let line: CodexLine = serde_json::from_str(line).ok()?;
    let payload = line.payload?;
    if context {
        if let Some(model) = payload.model {
            transcript.model = model;
        }
        return None;
    }
    if payload.kind.as_deref() != Some("token_count") {
        return None;
    }
    let at = unix(line.timestamp.as_deref()?)?;
    let total = payload.info.and_then(|info| info.total_token_usage);
    let turn = total.and_then(|total| {
        let last = std::mem::replace(&mut transcript.codex_total, total);
        let grew = |now: u64, then: u64| now.saturating_sub(then);
        let (input, cached, output) = (
            grew(total.input_tokens, last.input_tokens),
            grew(total.cached_input_tokens, last.cached_input_tokens),
            grew(total.output_tokens, last.output_tokens),
        );
        // Codex counts cached input inside the input; kept apart here, as Claude reports it.
        let usage = Usage {
            input: input.saturating_sub(cached),
            output,
            cache_read: cached,
            ..Usage::default()
        };
        (usage.total() > 0).then_some(Turn {
            key: None,
            model: None,
            usage,
        })
    });
    let limits = payload.rate_limits.map(|limits| {
        [limits.primary, limits.secondary]
            .into_iter()
            .flatten()
            .filter_map(|limit| {
                Some(Limit {
                    used: limit.used_percent.clamp(0.0, 100.0),
                    window_minutes: limit.window_minutes,
                    resets_at: limit.resets_at?,
                })
            })
            .collect::<Vec<_>>()
    });
    Some(Read {
        at,
        turn,
        limits: limits.filter(|limits| !limits.is_empty()),
    })
}

/// `2026-12-02T17:52:05.832Z` (or with a `+hh:mm` offset) as unix seconds.
pub(super) fn unix(stamp: &str) -> Option<i64> {
    let number = |range: std::ops::Range<usize>| -> Option<i64> { stamp.get(range)?.parse().ok() };
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    let zone = stamp[19..].trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match zone.as_bytes().first() {
        Some(b'Z') | None => 0,
        Some(sign @ (b'+' | b'-')) => {
            let hours: i64 = zone.get(1..3)?.parse().ok()?;
            let minutes: i64 = zone.get(4..6)?.parse().ok()?;
            let offset = hours * 3600 + minutes * 60;
            if *sign == b'+' { offset } else { -offset }
        }
        Some(_) => return None,
    };
    let days = days_from_civil(year, month, day);
    Some(days * DAY + hour * 3600 + minute * 60 + second - offset)
}

/// Days from 1970-01-01 to a proleptic Gregorian date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_read_as_unix_seconds() {
        assert_eq!(unix("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(unix("2026-12-02T17:52:05.832Z"), Some(1_796_233_925));
        assert_eq!(unix("2026-12-02T18:52:05+01:00"), Some(1_796_233_925));
        assert_eq!(unix("2000-02-29T00:00:00Z"), Some(951_782_400));
        assert_eq!(unix("garbage"), None);
    }
}
