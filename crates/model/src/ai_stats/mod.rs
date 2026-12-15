//! The AI stats kit's rules, after Droppy's: how long you worked with coding agents, the tokens
//! each used, what Claude's would have cost at API prices, your streak of days, and Codex's plan
//! limits. Read from the transcripts Claude Code and Codex keep on disk, one line
//! at a time; nothing here touches a file or reads the clock.

mod lines;

use std::collections::{BTreeMap, HashSet};

use lines::{CodexUsage, Read, Turn, claude, codex};

/// The card looks this far back; older transcripts aren't read.
pub const WINDOW_DAYS: i64 = 30;
/// A gap between two events up to this long counts as working; a longer one is a break.
const IDLE_SECS: i64 = 5 * 60;
const DAY: i64 = 86_400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Claude,
    Codex,
}

/// Tokens by the agent that used them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tokens {
    pub claude: u64,
    pub codex: u64,
}

impl Tokens {
    pub fn total(self) -> u64 {
        self.claude + self.codex
    }

    fn add(&mut self, tool: Tool, count: u64) {
        match tool {
            Tool::Claude => self.claude += count,
            Tool::Codex => self.codex += count,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    /// Written to the prompt cache for five minutes, and for an hour.
    pub cache_write_5m: u64,
    pub cache_write_1h: u64,
    pub cache_read: u64,
}

impl Usage {
    pub fn total(self) -> u64 {
        self.input + self.output + self.cache_write_5m + self.cache_write_1h + self.cache_read
    }
}

/// Claude API prices in dollars per million tokens: input, output, cache read. Cache writes
/// are 1.25× input for five minutes and 2× for an hour. Longest prefix first.
const PRICES: [(&str, f64, f64, f64); 17] = [
    ("claude-fable-5-2", 8.0, 40.0, 0.20),
    ("claude-mythos-5-2", 8.0, 40.0, 0.20),
    ("claude-fable-5", 10.0, 50.0, 1.0),
    ("claude-mythos-5", 10.0, 50.0, 1.0),
    ("claude-opus-5-5", 4.0, 20.0, 0.20),
    ("claude-opus-5", 5.0, 25.0, 0.50),
    ("claude-opus-4-8", 5.0, 25.0, 0.50),
    ("claude-opus-4-7", 5.0, 25.0, 0.50),
    ("claude-opus-4-6", 5.0, 25.0, 0.50),
    ("claude-opus-4-5", 5.0, 25.0, 0.50),
    ("claude-opus-4", 15.0, 75.0, 1.50),
    ("claude-sonnet-5-5", 2.0, 10.0, 0.10),
    ("claude-sonnet-5", 2.0, 10.0, 0.20),
    ("claude-sonnet-4", 3.0, 15.0, 0.30),
    ("claude-haiku-5-5", 0.10, 0.50, 0.01),
    ("claude-haiku-4-5", 1.0, 5.0, 0.10),
    ("claude-3-5-haiku", 0.80, 4.0, 0.08),
];

/// What `usage` on `model` costs at Claude's API prices; None for a model with no known price.
pub fn cost(model: &str, usage: Usage) -> Option<f64> {
    let (_, input, output, read) = PRICES
        .iter()
        .filter(|(prefix, ..)| model.starts_with(prefix))
        .max_by_key(|(prefix, ..)| prefix.len())?;
    let million = |tokens: u64, price: f64| tokens as f64 / 1e6 * price;
    Some(
        million(usage.input, *input)
            + million(usage.output, *output)
            + million(usage.cache_write_5m, input * 1.25)
            + million(usage.cache_write_1h, input * 2.0)
            + million(usage.cache_read, *read),
    )
}

/// One of a plan's limits, as Codex last reported it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    pub used: f32,
    pub window_minutes: u32,
    /// Unix seconds.
    pub resets_at: i64,
}

impl Limit {
    /// How much of the window is still to use, as a fraction.
    pub fn left(self) -> f32 {
        (1.0 - self.used / 100.0).clamp(0.0, 1.0)
    }

    /// How much of the window is still to run at `now` (unix seconds), as a fraction: the
    /// pace to keep so the allowance lasts. `left` above it means you are ahead.
    pub fn time_left(self, now: i64) -> f32 {
        let window = i64::from(self.window_minutes) * 60;
        ((self.resets_at - now) as f32 / window as f32).clamp(0.0, 1.0)
    }

    /// Seconds until it resets at `now`.
    pub fn resets_in(self, now: i64) -> i64 {
        (self.resets_at - now).max(0)
    }

    /// Short name of its window: `5h`, `Week`, `Month`.
    pub fn label(self) -> String {
        match self.window_minutes {
            m if m >= 28 * 24 * 60 => "Month".into(),
            m if m >= 7 * 24 * 60 => "Week".into(),
            m if m >= 24 * 60 => format!("{}d", m / (24 * 60)),
            m => format!("{}h", (m / 60).max(1)),
        }
    }
}

/// What the reader keeps of one transcript between reads.
#[derive(Debug)]
pub struct Transcript {
    tool: Tool,
    /// The model Codex says it runs (Claude names it on every turn).
    model: String,
    /// Codex's running total, as last counted.
    codex_total: CodexUsage,
}

impl Transcript {
    pub fn new(tool: Tool) -> Self {
        Transcript {
            tool,
            model: String::new(),
            codex_total: CodexUsage::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Day {
    tokens: Tokens,
    cost: f64,
}

/// Everything read so far, by local day. `offset` is the local time's offset from UTC in
/// seconds, so a day starts at local midnight.
#[derive(Debug, Default)]
pub struct Ledger {
    offset: i64,
    days: BTreeMap<i64, Day>,
    /// Each agent's events by unix second, merged across transcripts so two agents running at
    /// once count once.
    events: Vec<i64>,
    /// Claude repeats a turn's usage on each line of its reply; counted once by message id.
    counted: HashSet<u64>,
    sessions: BTreeMap<i64, HashSet<u64>>,
    limits: Option<(i64, Vec<Limit>)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Summary {
    pub minutes: u32,
    pub tokens: Tokens,
    /// Claude's tokens at API prices, in dollars.
    pub cost: f64,
    pub sessions: u32,
}

/// The card's figures at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// Today, the last 7 days and the last 30, in [`Period`]'s order.
    pub periods: [Summary; 3],
    /// Each of the last [`WINDOW_DAYS`] days' tokens, today last.
    pub daily: Vec<Tokens>,
    pub streak: u32,
    pub limits: Vec<Limit>,
}

impl Report {
    pub fn summary(&self, period: Period) -> Summary {
        self.periods[period as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Today,
    Week,
    Month,
}

impl Period {
    pub fn days(self) -> i64 {
        match self {
            Period::Today => 1,
            Period::Week => 7,
            Period::Month => WINDOW_DAYS,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Period::Today => "Today",
            Period::Week => "7 days",
            Period::Month => "30 days",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Period::Today => Period::Week,
            Period::Week => Period::Month,
            Period::Month => Period::Today,
        }
    }
}

impl Ledger {
    pub fn new(offset: i64) -> Self {
        Ledger {
            offset,
            ..Ledger::default()
        }
    }

    fn day(&self, unix: i64) -> i64 {
        (unix + self.offset).div_euclid(DAY)
    }

    /// The local day `unix` falls on.
    pub fn today(&self, unix: i64) -> i64 {
        self.day(unix)
    }

    /// Take in one line of the transcript `session` (any id unique to the file).
    pub fn read(&mut self, transcript: &mut Transcript, session: u64, line: &str) {
        let read = match transcript.tool {
            Tool::Claude => claude(line),
            Tool::Codex => codex(transcript, line),
        };
        let Some(Read { at, turn, limits }) = read else {
            return;
        };
        if let Some(limits) = limits
            && self.limits.as_ref().is_none_or(|(seen, _)| *seen <= at)
        {
            self.limits = Some((at, limits));
        }
        let Some(Turn { key, model, usage }) = turn else {
            return;
        };
        if let Some(key) = key
            && !self.counted.insert(key)
        {
            return;
        }
        let model = model.as_deref().unwrap_or(&transcript.model);
        let tool = transcript.tool;
        let day = self.day(at);
        let entry = self.days.entry(day).or_default();
        entry.tokens.add(tool, usage.total());
        entry.cost += cost(model, usage).unwrap_or(0.0);
        self.events.push(at);
        self.sessions.entry(day).or_default().insert(session);
    }

    /// The period ending on `today` (a day from [`Ledger::today`]).
    fn summary(&mut self, period: Period, today: i64) -> Summary {
        let first = today - period.days() + 1;
        let mut summary = Summary::default();
        for (_, day) in self.days.range(first..=today) {
            summary.tokens.claude += day.tokens.claude;
            summary.tokens.codex += day.tokens.codex;
            summary.cost += day.cost;
        }
        summary.sessions = (self.sessions.range(first..=today))
            .map(|(_, sessions)| sessions.len() as u32)
            .sum();
        self.events.sort_unstable();
        self.events.dedup();
        let in_period = |at: &&i64| (first..=today).contains(&self.day(**at));
        let events: Vec<i64> = self.events.iter().filter(in_period).copied().collect();
        let worked: i64 = (events.windows(2))
            .map(|pair| (pair[1] - pair[0]).min(IDLE_SECS))
            .sum();
        summary.minutes = (worked / 60) as u32;
        summary
    }

    /// Days in a row with an agent at work, up to `today`; today not yet counts as kept.
    fn streak(&self, today: i64) -> u32 {
        let worked = |day: i64| self.days.get(&day).is_some_and(|d| d.tokens.total() > 0);
        let mut day = if worked(today) { today } else { today - 1 };
        let mut streak = 0;
        while worked(day) {
            streak += 1;
            day -= 1;
        }
        streak
    }

    /// What the card shows at `now` (unix seconds): each period, the streak and Codex's limits.
    pub fn report(&mut self, now: i64) -> Report {
        let today = self.today(now);
        let since = now - (WINDOW_DAYS + 1) * DAY;
        self.events.retain(|at| *at >= since);
        Report {
            periods: [Period::Today, Period::Week, Period::Month]
                .map(|period| self.summary(period, today)),
            daily: (today - WINDOW_DAYS + 1..=today)
                .map(|day| {
                    self.days
                        .get(&day)
                        .map_or_else(Tokens::default, |d| d.tokens)
                })
                .collect(),
            streak: self.streak(today),
            limits: self.limits(now),
        }
    }

    /// Codex's plan limits as last reported, those yet to reset at `now`.
    fn limits(&self, now: i64) -> Vec<Limit> {
        let Some((_, limits)) = &self.limits else {
            return Vec::new();
        };
        (limits.iter())
            .filter(|limit| limit.resets_at > now)
            .copied()
            .collect()
    }
}

/// A token count as the card prints it: `950`, `12.4K`, `3.1M`, `1.2B`.
pub fn tokens(count: u64) -> String {
    let count = count as f64;
    match count {
        c if c >= 1e9 => format!("{:.1}B", c / 1e9),
        c if c >= 1e6 => format!("{:.1}M", c / 1e6),
        c if c >= 1e3 => format!("{:.1}K", c / 1e3),
        c => format!("{c:.0}"),
    }
}

/// Dollars as the card prints them: `$0.42`, `$41.20`, `$1,204`.
pub fn dollars(amount: f64) -> String {
    if amount < 1000.0 {
        return format!("${amount:.2}");
    }
    let whole = format!("{:.0}", amount);
    let mut out = String::new();
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    format!("${out}")
}

/// Time worked as the card prints it: `25m`, `3h 05m`.
pub fn worked(minutes: u32) -> String {
    match minutes {
        0..60 => format!("{minutes}m"),
        _ => format!("{}h {:02}m", minutes / 60, minutes % 60),
    }
}

/// Time until a limit resets: `12m`, `2h 14m`, `3d 4h`.
pub fn resets_in(secs: i64) -> String {
    let minutes = secs.max(0) / 60;
    match minutes {
        0..60 => format!("{}m", minutes.max(1)),
        60..1440 => format!("{}h {:02}m", minutes / 60, minutes % 60),
        _ => format!("{}d {}h", minutes / 1440, minutes % 1440 / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::lines::unix;
    use super::*;

    const NOON: &str = "2026-12-02T12:00:00.000Z";

    fn claude_line(id: &str, stamp: &str, model: &str, input: u64, output: u64) -> String {
        format!(
            r#"{{"type":"assistant","timestamp":"{stamp}","message":{{"id":"{id}","model":"{model}","content":[{{"type":"text","text":"hi"}}],"usage":{{"input_tokens":{input},"output_tokens":{output},"cache_creation_input_tokens":1000000,"cache_read_input_tokens":1000000,"cache_creation":{{"ephemeral_5m_input_tokens":0,"ephemeral_1h_input_tokens":1000000}}}}}}}}"#
        )
    }

    #[test]
    fn prices_follow_the_longest_matching_model() {
        let usage = Usage {
            input: 1_000_000,
            output: 1_000_000,
            ..Usage::default()
        };
        assert_eq!(cost("claude-opus-5-5", usage), Some(24.0));
        assert_eq!(cost("claude-opus-5", usage), Some(30.0));
        assert_eq!(cost("claude-opus-4-1-20250805", usage), Some(90.0));
        assert_eq!(cost("gpt-6-luna", usage), None);
        let cached = Usage {
            cache_write_5m: 1_000_000,
            cache_write_1h: 1_000_000,
            cache_read: 1_000_000,
            ..Usage::default()
        };
        assert_eq!(cost("claude-sonnet-5-5", cached), Some(2.5 + 4.0 + 0.1));
    }

    #[test]
    fn a_claude_reply_counts_once_at_api_prices() {
        let mut ledger = Ledger::new(0);
        let mut transcript = Transcript::new(Tool::Claude);
        let reply = claude_line("msg_1", NOON, "claude-opus-5-5", 1_000_000, 0);
        ledger.read(&mut transcript, 1, &reply);
        ledger.read(&mut transcript, 1, &reply);
        ledger.read(
            &mut transcript,
            1,
            r#"{"type":"user","message":{"content":"hi"}}"#,
        );
        let today = ledger.today(unix(NOON).unwrap());
        let summary = ledger.summary(Period::Today, today);
        assert_eq!(summary.tokens.total(), 3_000_000);
        assert_eq!(summary.tokens.codex, 0);
        // 1M input at $4, 1M one-hour cache writes at $8, 1M cache reads at $0.20.
        assert!((summary.cost - 12.2).abs() < 1e-9, "{}", summary.cost);
        assert_eq!(summary.sessions, 1);
    }

    #[test]
    fn codex_turns_take_the_model_of_their_context_and_report_limits() {
        let mut ledger = Ledger::new(0);
        let mut transcript = Transcript::new(Tool::Codex);
        ledger.read(
            &mut transcript,
            7,
            r#"{"timestamp":"2026-12-02T12:00:00Z","type":"turn_context","payload":{"model":"gpt-6-luna"}}"#,
        );
        let count = |minute: u32, input: u64, cached: u64, output: u64, used: f64| {
            format!(
                r#"{{"timestamp":"2026-12-02T12:{minute:02}:00Z","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":{input},"cached_input_tokens":{cached},"output_tokens":{output}}}}},"rate_limits":{{"primary":{{"used_percent":{used},"window_minutes":300,"resets_at":1796240000}},"secondary":{{"used_percent":120.0,"window_minutes":10080,"resets_at":1796700000}}}}}}}}"#
            )
        };
        ledger.read(&mut transcript, 7, &count(1, 1000, 600, 50, 40.0));
        // Only the limits moved: the same total again adds nothing.
        ledger.read(&mut transcript, 7, &count(2, 1000, 600, 50, 42.0));
        let today = ledger.today(unix(NOON).unwrap());
        let summary = ledger.summary(Period::Today, today);
        assert_eq!((summary.tokens.codex, summary.cost), (1050, 0.0));
        ledger.read(&mut transcript, 7, &count(3, 1500, 700, 80, 42.0));
        assert_eq!(
            ledger.summary(Period::Today, today).tokens.codex,
            1050 + 530
        );
        let limits = ledger.limits(1_796_233_925);
        assert_eq!(limits.len(), 2);
        assert_eq!(
            (limits[0].label(), limits[0].used),
            ("5h".to_string(), 42.0)
        );
        assert_eq!(
            (limits[1].label(), limits[1].used),
            ("Week".to_string(), 100.0)
        );
        let week = ledger.limits(1_796_300_000);
        assert_eq!(week.len(), 1, "the 5h window has reset");
        assert_eq!(week[0].label(), "Week");
        assert!(ledger.limits(1_796_800_000).is_empty(), "all reset since");
    }

    #[test]
    fn time_worked_merges_agents_and_skips_breaks() {
        let mut ledger = Ledger::new(0);
        let mut one = Transcript::new(Tool::Claude);
        let mut two = Transcript::new(Tool::Claude);
        let at = |minute: u32| format!("2026-12-02T12:{minute:02}:00Z");
        for (i, minute) in [0, 2, 4, 30, 31].into_iter().enumerate() {
            let line = claude_line(&format!("a{i}"), &at(minute), "claude-opus-5-5", 1, 1);
            ledger.read(&mut one, 1, &line);
        }
        // A second agent at the same moments adds no time.
        for (i, minute) in [2, 4].into_iter().enumerate() {
            let line = claude_line(&format!("b{i}"), &at(minute), "claude-opus-5-5", 1, 1);
            ledger.read(&mut two, 2, &line);
        }
        let today = ledger.today(unix(NOON).unwrap());
        let summary = ledger.summary(Period::Today, today);
        assert_eq!(
            summary.minutes,
            2 + 2 + 5 + 1,
            "the 26-minute gap counts five"
        );
        assert_eq!(summary.sessions, 2);
    }

    #[test]
    fn days_start_at_local_midnight_and_streaks_count_back() {
        // Five hours behind UTC: 03:00Z on the 3rd is still the 2nd.
        let mut ledger = Ledger::new(-5 * 3600);
        let mut transcript = Transcript::new(Tool::Claude);
        let days = ["2026-11-29", "2026-12-01", "2026-12-02", "2026-12-03"];
        for (i, day) in days.iter().enumerate() {
            let line = claude_line(&format!("m{i}"), &format!("{day}T03:00:00Z"), "x", 5, 5);
            ledger.read(&mut transcript, 1, &line);
        }
        let dec_2 = ledger.today(unix("2026-12-02T20:00:00Z").unwrap());
        assert_eq!(ledger.today(unix("2026-12-03T03:00:00Z").unwrap()), dec_2);
        assert_eq!(ledger.streak(dec_2), 3, "today has work; the 29th has none");
        assert_eq!(ledger.streak(dec_2 + 1), 3, "tomorrow isn't over yet");
        assert_eq!(ledger.streak(dec_2 + 2), 0);
        // Each line carries 2M cached tokens beside its 10.
        assert_eq!(
            ledger.summary(Period::Week, dec_2).tokens.total(),
            4 * 2_000_010
        );
        assert_eq!(
            ledger.summary(Period::Today, dec_2 - 1).tokens.total(),
            2_000_010
        );
    }

    #[test]
    fn the_report_splits_each_day_by_agent_and_ends_today() {
        let mut ledger = Ledger::new(0);
        let mut claude = Transcript::new(Tool::Claude);
        let mut codex = Transcript::new(Tool::Codex);
        for (i, day) in ["2026-12-01", "2026-12-02"].iter().enumerate() {
            let line = claude_line(&format!("m{i}"), &format!("{day}T12:00:00Z"), "x", 5, 5);
            ledger.read(&mut claude, 1, &line);
        }
        ledger.read(
            &mut codex,
            2,
            r#"{"timestamp":"2026-12-02T13:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":70,"cached_input_tokens":0,"output_tokens":30}}}}"#,
        );
        let report = ledger.report(unix("2026-12-02T20:00:00Z").unwrap());
        assert_eq!(report.daily.len(), WINDOW_DAYS as usize);
        let today = report.daily[WINDOW_DAYS as usize - 1];
        assert_eq!((today.claude, today.codex), (2_000_010, 100));
        let yesterday = report.daily[WINDOW_DAYS as usize - 2];
        assert_eq!((yesterday.claude, yesterday.codex), (2_000_010, 0));
        assert_eq!(report.daily[0], Tokens::default());
        assert_eq!(report.summary(Period::Today).tokens, today);
    }

    #[test]
    fn a_limit_knows_what_is_left_and_when_it_resets() {
        let limit = Limit {
            used: 30.0,
            window_minutes: 300,
            resets_at: 10_000,
        };
        assert_eq!(limit.left(), 0.7);
        assert_eq!(limit.time_left(10_000 - 9_000), 0.5);
        assert_eq!(limit.time_left(20_000), 0.0, "past its reset");
        assert_eq!(limit.resets_in(4_000), 6_000);
        assert_eq!(limit.resets_in(20_000), 0);
        let over = Limit {
            used: 120.0,
            ..limit
        };
        assert_eq!(over.left(), 0.0);
    }

    #[test]
    fn card_figures() {
        assert_eq!(tokens(950), "950");
        assert_eq!(tokens(12_400), "12.4K");
        assert_eq!(tokens(3_140_000), "3.1M");
        assert_eq!(dollars(0.4249), "$0.42");
        assert_eq!(dollars(1204.4), "$1,204");
        assert_eq!(dollars(1_234_567.0), "$1,234,567");
        assert_eq!(worked(25), "25m");
        assert_eq!(worked(185), "3h 05m");
        assert_eq!(resets_in(20), "1m");
        assert_eq!(resets_in(25 * 60), "25m");
        assert_eq!(resets_in(134 * 60), "2h 14m");
        assert_eq!(resets_in(100 * 3600), "4d 4h");
    }
}
