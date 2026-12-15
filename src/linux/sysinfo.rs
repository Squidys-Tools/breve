//! The system's CPU times, memory, home disk, network traffic and uptime from `/proc` and
//! `statvfs`, for the stats kit. Each is a small read, fine on the UI thread.

use std::ffi::CString;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::time::Duration;

use model::stats::{Capacity, CpuTimes, Reading, Traffic, net_dev};

use crate::log::LogErr;

pub fn reading() -> Reading {
    Reading {
        cpu: cpu_times().log_err(),
        memory: memory().log_err(),
        disk: disk().log_err(),
        traffic: traffic().log_err(),
        uptime: uptime().log_err(),
    }
}

/// Idle, kernel (idle included, as Windows counts it) and user time across all processors.
fn cpu_times() -> io::Result<CpuTimes> {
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

fn memory() -> io::Result<Capacity> {
    let info = std::fs::read_to_string("/proc/meminfo")?;
    let kib = |name: &str| {
        (info.lines())
            .find_map(|line| line.strip_prefix(name)?.trim().strip_suffix("kB"))
            .and_then(|value| value.trim().parse::<u64>().ok())
            .map(|value| value * 1024)
    };
    Ok(Capacity {
        total: kib("MemTotal:").ok_or(io::ErrorKind::InvalidData)?,
        available: kib("MemAvailable:").ok_or(io::ErrorKind::InvalidData)?,
    })
}

/// The disk the home folder is on: what is free to you, not what root keeps back.
fn disk() -> io::Result<Capacity> {
    let home = std::env::home_dir().ok_or(io::ErrorKind::NotFound)?;
    let path = CString::new(home.as_os_str().as_bytes())?;
    let mut info: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: a NUL-terminated path and a statvfs to fill.
    if unsafe { libc::statvfs(path.as_ptr(), &raw mut info) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let block = info.f_frsize as u64;
    Ok(Capacity {
        total: info.f_blocks as u64 * block,
        available: info.f_bavail as u64 * block,
    })
}

/// Bytes through the interfaces backed by a device, as Windows counts its hardware interfaces:
/// loopback, bridges and VPN tunnels would count the same bytes twice.
fn traffic() -> io::Result<Traffic> {
    let text = std::fs::read_to_string("/proc/net/dev")?;
    Ok(net_dev(&text)
        .filter(|(name, _)| {
            Path::new("/sys/class/net")
                .join(name)
                .join("device")
                .exists()
        })
        .fold(Traffic::default(), |sum, (_, traffic)| Traffic {
            received: sum.received.saturating_add(traffic.received),
            sent: sum.sent.saturating_add(traffic.sent),
        }))
}

fn uptime() -> io::Result<Duration> {
    let text = std::fs::read_to_string("/proc/uptime")?;
    let seconds: f64 = (text.split_whitespace().next())
        .and_then(|seconds| seconds.parse().ok())
        .ok_or(io::ErrorKind::InvalidData)?;
    Ok(Duration::from_secs_f64(seconds.max(0.0)))
}
