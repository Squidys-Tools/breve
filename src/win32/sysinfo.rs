//! The system's CPU times, memory, home disk, network traffic and uptime, for the stats kit.
//! Each is one cheap kernel call, fine on the UI thread. And Windows' build, for reports.

use std::time::Duration;

use windows::Win32::Foundation::{ERROR_NOT_FOUND, FILETIME};
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfTable2, IF_TYPE_SOFTWARE_LOOPBACK, MIB_IF_ROW2, MIB_IF_TABLE2,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::SystemInformation::{
    GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::core::{HSTRING, w};

use model::stats::{Capacity, CpuTimes, Reading, Traffic};

use crate::log::LogErr;

pub fn reading() -> Reading {
    Reading {
        cpu: cpu_times().log_err(),
        memory: memory().log_err(),
        disk: disk().log_err(),
        traffic: traffic().log_err(),
        // SAFETY: no arguments.
        uptime: Some(Duration::from_millis(unsafe { GetTickCount64() })),
    }
}

/// Idle, kernel (idle included) and user time across all processors since boot.
fn cpu_times() -> windows::core::Result<CpuTimes> {
    let (mut idle, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    unsafe {
        GetSystemTimes(
            Some(&raw mut idle),
            Some(&raw mut kernel),
            Some(&raw mut user),
        )?
    };
    Ok(CpuTimes {
        idle: ticks(idle),
        kernel: ticks(kernel),
        user: ticks(user),
    })
}

fn memory() -> windows::core::Result<Capacity> {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe { GlobalMemoryStatusEx(&mut status)? };
    Ok(Capacity {
        total: status.ullTotalPhys,
        available: status.ullAvailPhys,
    })
}

/// The disk the home folder is on: what is free to you, quotas counted.
fn disk() -> windows::core::Result<Capacity> {
    let home = std::env::home_dir().ok_or(windows::core::Error::from(ERROR_NOT_FOUND))?;
    let (mut available, mut total) = (0u64, 0u64);
    unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(home.as_os_str()),
            Some(&raw mut available),
            Some(&raw mut total),
            None,
        )?
    };
    Ok(Capacity { total, available })
}

/// Bytes through the hardware interfaces that are up. Filter drivers and virtual adapters
/// stacked on a card report its bytes again, so only the card itself counts.
fn traffic() -> windows::core::Result<Traffic> {
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    // SAFETY: GetIfTable2 allocates the table, freed below whatever was read from it.
    unsafe { GetIfTable2(&raw mut table) }.ok()?;
    let rows: &[MIB_IF_ROW2] = unsafe {
        std::slice::from_raw_parts(
            (&raw const (*table).Table).cast(),
            (*table).NumEntries as usize,
        )
    };
    let sum = (rows.iter())
        .filter(|row| {
            let flags = row.InterfaceAndOperStatusFlags._bitfield;
            let (hardware, filter) = (flags & 1 != 0, flags & 2 != 0);
            hardware
                && !filter
                && row.OperStatus == IfOperStatusUp
                && row.Type != IF_TYPE_SOFTWARE_LOOPBACK
        })
        .fold(Traffic::default(), |sum, row| Traffic {
            received: sum.received.saturating_add(row.InOctets),
            sent: sum.sent.saturating_add(row.OutOctets),
        });
    // SAFETY: the table GetIfTable2 allocated, no longer borrowed.
    unsafe { FreeMibTable(table.cast()) };
    Ok(sum)
}

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

/// `24H2 (26100)`: Windows' version and build.
pub fn windows_build() -> Option<String> {
    let read = |name| {
        let mut buffer = [0u16; 64];
        let mut size = (buffer.len() * 2) as u32;
        // SAFETY: the buffer and its size in bytes go together.
        let got = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
                name,
                RRF_RT_REG_SZ,
                None,
                Some(buffer.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        got.is_ok().then(|| {
            let text = &buffer[..(size as usize / 2).min(buffer.len())];
            String::from_utf16_lossy(text.split(|&c| c == 0).next().unwrap_or_default())
        })
    };
    let build = read(w!("CurrentBuild"))?;
    Some(match read(w!("DisplayVersion")) {
        Some(version) => format!("{version} ({build})"),
        None => build,
    })
}
