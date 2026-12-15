//! The system's CPU times and memory from `/proc`, for the stats kit.

use std::io;

use model::stats::{CpuTimes, Memory};

/// Idle, kernel (idle included, as Windows counts it) and user time across all processors.
pub fn cpu_times() -> io::Result<CpuTimes> {
    let stat = std::fs::read_to_string("/proc/stat")?;
    let fields: Vec<u64> = (stat.lines().next())
        .and_then(|line| line.strip_prefix("cpu "))
        .ok_or(io::ErrorKind::InvalidData)?
        .split_whitespace()
        .filter_map(|field| field.parse().ok())
        .collect();
    let field = |at: usize| fields.get(at).copied().unwrap_or(0);
    // user nice system idle iowait irq softirq
    let idle = field(3) + field(4);
    let system = field(2) + field(5) + field(6);
    Ok(CpuTimes {
        idle,
        kernel: system + idle,
        user: field(0) + field(1),
    })
}

pub fn memory() -> io::Result<Memory> {
    let info = std::fs::read_to_string("/proc/meminfo")?;
    let kib = |name: &str| {
        (info.lines())
            .find_map(|line| line.strip_prefix(name)?.trim().strip_suffix("kB"))
            .and_then(|value| value.trim().parse::<u64>().ok())
            .map(|value| value * 1024)
    };
    Ok(Memory {
        total: kib("MemTotal:").ok_or(io::ErrorKind::InvalidData)?,
        available: kib("MemAvailable:").ok_or(io::ErrorKind::InvalidData)?,
    })
}
