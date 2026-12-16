//! The AI stats kit's rules, after T3 Code's usage page: what each coding agent's tokens would
//! have cost at API prices, the tokens by kind, how long you worked with them, your streak of days,
//! and Codex's plan limits. Read from the transcripts Claude Code and Codex keep on disk, one line
//! at a time; nothing here touches a file or reads the clock.

mod lines;
mod prices;

use std::collections::{BTreeMap, HashMap, HashSet};

use lines::{CodexUsage, Read, Turn, claude, codex};
pub use prices::{Prices, Rates};

/// The card looks this far back; older transcripts aren't read.
pub const WINDOW_DAYS: i64 = 30;
/// A gap between two events up to this long counts as working; a longer one is a break.
const IDLE_SECS: i64 = 5 * 60;
const DAY: i64 = 86_400;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

    pub fn cache_write(self) -> u64 {
        self.cache_write_5m + self.cache_write_1h
    }

    fn add(&mut self, other: Usage) {
        self.input += other.input;
        self.output += other.output;
        self.cache_write_5m += other.cache_write_5m;
        self.cache_write_1h += other.cache_write_1h;
        self.cache_read += other.cache_read;
    }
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

/// One local day's usage, by agent and model, and the transcripts that added to it.
#[derive(Debug, Default)]
struct Day {
    models: HashMap<(Tool, String), Usage>,
    sessions: HashSet<(Tool, u64)>,
}

/// Everything read so far, by local day. `offset` is the local time's offset from UTC in
/// seconds, so a day starts at local midnight. Costs are worked out when a report is made, so
/// prices fetched later apply to what was read before.
#[derive(Debug, Default)]
pub struct Ledger {
    offset: i64,
    days: BTreeMap<i64, Day>,
    /// Each agent's events by unix second, merged across transcripts so two agents running at
    /// once count once.
    events: Vec<i64>,
    /// Claude repeats a turn's usage on each line of its reply; counted once by message id.
    counted: HashSet<u64>,
    limits: Option<(i64, Vec<Limit>)>,
}

/// One agent's share of a period.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Agent {
    pub usage: Usage,
    /// At API prices, in dollars.
    pub cost: f64,
    pub sessions: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Summary {
    pub minutes: u32,
    pub claude: Agent,
    pub codex: Agent,
    /// What reading from the prompt cache saved, in dollars.
    pub cache_savings: f64,
}

impl Summary {
    pub fn agent(&self, tool: Tool) -> Agent {
        match tool {
            Tool::Claude => self.claude,
            Tool::Codex => self.codex,
        }
    }

    pub fn tokens(&self) -> Tokens {
        Tokens {
            claude: self.claude.usage.total(),
            codex: self.codex.usage.total(),
        }
    }

    pub fn cost(&self) -> f64 {
        self.claude.cost + self.codex.cost
    }

    pub fn sessions(&self) -> u32 {
        self.claude.sessions + self.codex.sessions
    }

    /// Both agents' tokens by kind.
    pub fn usage(&self) -> Usage {
        let mut usage = self.claude.usage;
        usage.add(self.codex.usage);
        usage
    }
}

/// One day of the chart: each agent's tokens and their cost.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Daily {
    pub tokens: Tokens,
    pub claude_cost: f64,
    pub codex_cost: f64,
}

/// The card's figures at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// Today, the last 7 days and the last 30, in [`Period`]'s order.
    pub periods: [Summary; 3],
    /// Each of the last [`WINDOW_DAYS`] days, today last.
    pub daily: Vec<Daily>,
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
    pub const ALL: [Period; 3] = [Period::Today, Period::Week, Period::Month];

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
            Period::Week => "7d",
            Period::Month => "30d",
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
        entry
            .models
            .entry((tool, model.to_string()))
            .or_default()
            .add(usage);
        entry.sessions.insert((tool, session));
        self.events.push(at);
    }

    /// The period ending on `today` (a day from [`Ledger::today`]), priced at `prices`.
    fn summary(&mut self, period: Period, today: i64, prices: &Prices) -> Summary {
        let first = today - period.days() + 1;
        let mut summary = Summary::default();
        let mut sessions = HashSet::new();
        for (_, day) in self.days.range(first..=today) {
            for ((tool, model), usage) in &day.models {
                let agent = match tool {
                    Tool::Claude => &mut summary.claude,
                    Tool::Codex => &mut summary.codex,
                };
                agent.usage.add(*usage);
                if let Some(rates) = prices.rates(model) {
                    agent.cost += rates.cost(*usage);
                    summary.cache_savings += rates.cache_savings(*usage);
                }
            }
            sessions.extend(day.sessions.iter().copied());
        }
        for (tool, _) in sessions {
            match tool {
                Tool::Claude => summary.claude.sessions += 1,
                Tool::Codex => summary.codex.sessions += 1,
            }
        }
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

    /// One day's tokens and cost for the chart.
    fn daily(&self, day: i64, prices: &Prices) -> Daily {
        let mut daily = Daily::default();
        let Some(day) = self.days.get(&day) else {
            return daily;
        };
        for ((tool, model), usage) in &day.models {
            daily.tokens.add(*tool, usage.total());
            let cost = prices.rates(model).map_or(0.0, |rates| rates.cost(*usage));
            match tool {
                Tool::Claude => daily.claude_cost += cost,
                Tool::Codex => daily.codex_cost += cost,
            }
        }
        daily
    }

    /// Days in a row with an agent at work, up to `today`; today not yet counts as kept.
    fn streak(&self, today: i64) -> u32 {
        let worked = |day: i64| {
            (self.days.get(&day)).is_some_and(|d| d.models.values().any(|usage| usage.total() > 0))
        };
        let mut day = if worked(today) { today } else { today - 1 };
        let mut streak = 0;
        while worked(day) {
            streak += 1;
            day -= 1;
        }
        streak
    }

    /// What the card shows at `now` (unix seconds), priced at `prices`: each period, the
    /// streak and Codex's limits.
    pub fn report(&mut self, now: i64, prices: &Prices) -> Report {
        let today = self.today(now);
        let since = now - (WINDOW_DAYS + 1) * DAY;
        self.events.retain(|at| *at >= since);
        Report {
            periods: Period::ALL.map(|period| self.summary(period, today, prices)),
            daily: (today - WINDOW_DAYS + 1..=today)
                .map(|day| self.daily(day, prices))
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
mod tests;
