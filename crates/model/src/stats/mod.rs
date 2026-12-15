//! The system stats kit's rules: CPU usage and network speed from two samples of running totals,
//! memory and disk in use, the rolling histories the graphs draw, and how they read on the card.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How often the card samples while it is on screen.
pub const INTERVAL: Duration = Duration::from_secs(1);
/// Points each graph keeps.
pub const CAPACITY: usize = 40;
/// A previous sample older than this is from before the card was last put away: the next one
/// is a fresh baseline, not a long average.
const STALE: Duration = Duration::from_secs(3);
const KIB: f64 = 1024.0;
const GIB: f64 = (1u64 << 30) as f64;
const TIB: f64 = (1u64 << 40) as f64;

/// The system's times since boot, in 100 ns units, as Windows reports them: `kernel`
/// includes `idle`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CpuTimes {
    pub idle: u64,
    pub kernel: u64,
    pub user: u64,
}

/// How busy the CPU was between two samples, 0 to 1; `None` if no time passed between them.
pub fn cpu_usage(before: CpuTimes, after: CpuTimes) -> Option<f32> {
    let idle = after.idle.wrapping_sub(before.idle);
    let total = after
        .kernel
        .wrapping_sub(before.kernel)
        .wrapping_add(after.user.wrapping_sub(before.user));
    if total == 0 {
        return None;
    }
    let busy = total.saturating_sub(idle);
    Some((busy as f64 / total as f64).clamp(0.0, 1.0) as f32)
}

/// Memory or a disk, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capacity {
    pub total: u64,
    pub available: u64,
}

impl Capacity {
    fn used(self) -> u64 {
        self.total.saturating_sub(self.available)
    }

    /// The fraction in use, 0 to 1.
    pub fn load(self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        (self.used() as f64 / self.total as f64).clamp(0.0, 1.0) as f32
    }

    /// Used and total as Droppy reads them: "14.4 / 24 GB", "212 / 512 GB", "1.4 / 2 TB".
    pub fn amount(self) -> String {
        let (unit, name) = match self.total as f64 >= TIB * 0.95 {
            true => (TIB, "TB"),
            false => (GIB, "GB"),
        };
        let used = self.used() as f64 / unit;
        let total = (self.total as f64 / unit).round();
        match used < 100.0 {
            true => format!("{used:.1} / {total} {name}"),
            false => format!("{used:.0} / {total} {name}"),
        }
    }
}

/// How full memory or a disk is, for its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strain {
    Calm,
    High,
    Full,
}

pub fn strain(load: f32) -> Strain {
    match load {
        load if load >= 0.9 => Strain::Full,
        load if load >= 0.8 => Strain::High,
        _ => Strain::Calm,
    }
}

/// Bytes through the network interfaces since they came up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Traffic {
    pub received: u64,
    pub sent: u64,
}

/// Network speed in bytes a second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rate {
    pub down: f64,
    pub up: f64,
}

/// The speed between two samples `elapsed` apart. An interface going away shrinks the totals;
/// that reads as nothing moving, not a wrapped counter.
pub fn rate(before: Traffic, after: Traffic, elapsed: Duration) -> Option<Rate> {
    let seconds = elapsed.as_secs_f64();
    if seconds <= 0.0 {
        return None;
    }
    let per_second = |from: u64, to: u64| to.saturating_sub(from) as f64 / seconds;
    Some(Rate {
        down: per_second(before.received, after.received),
        up: per_second(before.sent, after.sent),
    })
}

/// A speed in two or three figures: "0 KB/s", "84 KB/s", "1.2 MB/s", "12 MB/s".
pub fn speed(bytes_per_second: f64) -> String {
    let mut value = bytes_per_second.max(0.0) / KIB;
    let mut unit = "KB/s";
    for bigger in ["MB/s", "GB/s"] {
        if value.round() < 1000.0 {
            break;
        }
        value /= KIB;
        unit = bigger;
    }
    match unit != "KB/s" && value < 9.95 {
        true => format!("{value:.1} {unit}"),
        false => format!("{value:.0} {unit}"),
    }
}

/// A fraction as a whole percent, without the sign: "31".
pub fn percent(fraction: f32) -> String {
    let percent = (fraction.clamp(0.0, 1.0) * 100.0).round() as u32;
    percent.to_string()
}

/// The interfaces in Linux's `/proc/net/dev`: each name with the bytes it received and sent.
pub fn net_dev(text: &str) -> impl Iterator<Item = (&str, Traffic)> {
    text.lines().filter_map(|line| {
        let (name, counters) = line.split_once(':')?;
        let mut fields = counters.split_whitespace();
        let received = fields.next()?.parse().ok()?;
        // Receive's bytes, packets, errs, drop, fifo, frame, compressed and multicast, then sent.
        let sent = fields.nth(7)?.parse().ok()?;
        Some((name.trim(), Traffic { received, sent }))
    })
}

/// The last `CAPACITY` values, oldest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History(VecDeque<f32>);

impl History {
    pub fn push(&mut self, value: f32) {
        if self.0.len() == CAPACITY {
            self.0.pop_front();
        }
        self.0.push_back(value);
    }

    pub fn values(&self) -> impl Iterator<Item = f32> + '_ {
        self.0.iter().copied()
    }

    /// The value the graph's top stands for: a little over the highest point, and never under a
    /// quarter, so a quiet CPU still moves and an idle one stays low.
    pub fn ceiling(&self) -> f32 {
        let highest = self.values().fold(0.0f32, f32::max);
        (highest * 1.25).clamp(0.25, 1.0)
    }
}

/// The speed the network graph's top stands for: a little over the fastest either way, and never
/// under a trickle's worth, so background chatter stays low.
pub fn network_ceiling(down: &History, up: &History) -> f32 {
    let fastest = down.values().chain(up.values()).fold(0.0f32, f32::max);
    (fastest * 1.15).max(QUIET)
}

/// A rate no busier than background chatter, in bytes a second.
const QUIET: f32 = 32.0 * 1024.0;

/// A running total's last sample, to measure the next against while it is fresh.
#[derive(Clone, Copy, Debug, Default)]
struct Baseline<T>(Option<(T, Instant)>);

impl<T: Copy> Baseline<T> {
    /// Keep `value` as the new baseline; the previous one and how long ago it was taken, if it
    /// is fresh enough to measure against.
    fn advance(&mut self, value: T, now: Instant) -> Option<(T, Duration)> {
        let before = self.0.replace((value, now))?;
        let elapsed = now.saturating_duration_since(before.1);
        (elapsed < STALE).then_some((before.0, elapsed))
    }
}

/// One sample's readings; any of them may have failed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Reading {
    pub cpu: Option<CpuTimes>,
    pub memory: Option<Capacity>,
    pub disk: Option<Capacity>,
    pub traffic: Option<Traffic>,
}

/// What the card shows, kept between openings.
#[derive(Clone, Debug, Default)]
pub struct Stats {
    cpu_baseline: Baseline<CpuTimes>,
    traffic_baseline: Baseline<Traffic>,
    sampled: Option<Instant>,
    cpu: Option<f32>,
    memory: Option<Capacity>,
    disk: Option<Capacity>,
    rate: Option<Rate>,
    cpu_history: History,
    down_history: History,
    up_history: History,
}

impl Stats {
    /// When the next sample is due: at once if the last one is stale (a baseline for the CPU,
    /// and fresh memory), else a sampling interval on.
    pub fn next_sample(&self, now: Instant) -> Duration {
        match self.sampled {
            Some(at) if now.saturating_duration_since(at) < STALE => INTERVAL,
            Some(_) | None => Duration::ZERO,
        }
    }

    /// Take one sample; a reading that failed keeps what the card showed.
    pub fn sample(&mut self, reading: Reading, now: Instant) {
        self.sampled = Some(now);
        if let Some(times) = reading.cpu
            && let Some((before, _)) = self.cpu_baseline.advance(times, now)
            && let Some(usage) = cpu_usage(before, times)
        {
            self.cpu = Some(usage);
            self.cpu_history.push(usage);
        }
        if let Some(traffic) = reading.traffic
            && let Some((before, elapsed)) = self.traffic_baseline.advance(traffic, now)
            && let Some(rate) = rate(before, traffic, elapsed)
        {
            self.rate = Some(rate);
            self.down_history.push(rate.down as f32);
            self.up_history.push(rate.up as f32);
        }
        self.memory = reading.memory.or(self.memory);
        self.disk = reading.disk.or(self.disk);
    }

    /// The CPU's last usage, if two samples have been taken.
    pub fn cpu(&self) -> Option<f32> {
        self.cpu
    }

    pub fn memory(&self) -> Option<Capacity> {
        self.memory
    }

    pub fn disk(&self) -> Option<Capacity> {
        self.disk
    }

    /// The network's last speed, if two samples have been taken.
    pub fn rate(&self) -> Option<Rate> {
        self.rate
    }

    pub fn cpu_history(&self) -> &History {
        &self.cpu_history
    }

    /// Download and upload speeds, in bytes a second.
    pub fn network_history(&self) -> (&History, &History) {
        (&self.down_history, &self.up_history)
    }
}

#[cfg(test)]
mod tests;
