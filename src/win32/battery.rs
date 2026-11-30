//! The battery: Windows calls back when the power source, the charge or the saver changes (and
//! once with the current state when asked), on a thread of its own. Nothing polls.

use std::mem::offset_of;
use std::sync::OnceLock;

use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, GetSystemPowerStatus, POWERBROADCAST_SETTING,
    PowerSettingRegisterNotification, SYSTEM_POWER_STATUS,
};
use windows::Win32::System::SystemServices::{
    GUID_ACDC_POWER_SOURCE, GUID_BATTERY_PERCENTAGE_REMAINING, GUID_POWER_SAVING_STATUS,
};
use windows::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_CALLBACK;
use windows::core::GUID;

use model::hud::{Power, Saver};

/// WinNT.h's, from Windows 11 24H2; the `windows` crate lacks it. Its value really is RFC 4122's
/// sample UUID. Older Windows never sends it, and Battery Saver's status stands in.
const GUID_ENERGY_SAVER_STATUS: GUID = GUID::from_u128(0x550e8400_e29b_41d4_a716_446655440000);

pub enum Reading {
    Power(Power),
    Saver(Saver),
}

static REPORT: OnceLock<Box<dyn Fn(Reading) + Send + Sync>> = OnceLock::new();
/// `BatteryFlag`: the machine has no battery.
const NO_BATTERY: u8 = 128;
/// `BatteryFlag`: not known yet.
const UNKNOWN: u8 = 255;

/// Report every change of the battery to `report`. A machine without one reports nothing.
pub fn watch(report: impl Fn(Reading) + Send + Sync + 'static) {
    if REPORT.set(Box::new(report)).is_err() || !has_battery() {
        return;
    }
    // Windows keeps the pointer for as long as the registration lives: the life of the app.
    let params: &'static DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS =
        Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(changed),
            Context: std::ptr::null_mut(),
        }));
    for setting in [
        GUID_ACDC_POWER_SOURCE,
        GUID_BATTERY_PERCENTAGE_REMAINING,
        GUID_ENERGY_SAVER_STATUS,
        GUID_POWER_SAVING_STATUS,
    ] {
        let mut handle = std::ptr::null_mut();
        // SAFETY: `params` lives for the rest of the process.
        let result = unsafe {
            PowerSettingRegisterNotification(
                &setting,
                DEVICE_NOTIFY_CALLBACK,
                HANDLE(params as *const _ as *mut _),
                &mut handle,
            )
        };
        if result != ERROR_SUCCESS {
            eprintln!("topsy: no battery notifications for {setting:?}: {result:?}");
        }
    }
}

unsafe extern "system" fn changed(
    _context: *const core::ffi::c_void,
    _type: u32,
    setting: *const core::ffi::c_void,
) -> u32 {
    // SAFETY: a power-setting callback gets a `POWERBROADCAST_SETTING` that lives for the call.
    let reading = match unsafe { saver(setting.cast()) } {
        Some(saver) => Some(Reading::Saver(saver)),
        None => read().map(Reading::Power),
    };
    if let (Some(report), Some(reading)) = (REPORT.get(), reading) {
        report(reading);
    }
    0
}

/// The saver's state, if `setting` is a saver's and carries its DWORD.
///
/// # Safety
/// `setting` is null or points to a `POWERBROADCAST_SETTING` followed by its `DataLength` bytes.
unsafe fn saver(setting: *const POWERBROADCAST_SETTING) -> Option<Saver> {
    // SAFETY: as the caller promises.
    let header = unsafe { setting.as_ref() }?;
    let guid = header.PowerSetting;
    if guid != GUID_ENERGY_SAVER_STATUS && guid != GUID_POWER_SAVING_STATUS
        || (header.DataLength as usize) < size_of::<u32>()
    {
        return None;
    }
    // SAFETY: `DataLength` says the DWORD is there, running past the struct's one-byte array.
    let value = unsafe {
        setting
            .cast::<u8>()
            .add(offset_of!(POWERBROADCAST_SETTING, Data))
            .cast::<u32>()
            .read_unaligned()
    };
    // ENERGY_SAVER_STATUS is 0 off, 1 standard, 2 high savings; Battery Saver is 0 off, 1 on.
    Some(if guid == GUID_ENERGY_SAVER_STATUS {
        Saver::EnergySaver(value != 0)
    } else {
        Saver::BatterySaver(value != 0)
    })
}

fn status() -> Option<SYSTEM_POWER_STATUS> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: `status` is a valid out pointer.
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    Some(status)
}

/// Only a definite "no battery" counts; a battery whose state isn't known yet still gets watched.
fn has_battery() -> bool {
    status().is_none_or(|s| s.BatteryFlag == UNKNOWN || s.BatteryFlag & NO_BATTERY == 0)
}

fn read() -> Option<Power> {
    let status = status()?;
    let unknown = status.BatteryLifePercent > 100
        || status.BatteryFlag == UNKNOWN
        || status.ACLineStatus == UNKNOWN;
    (status.BatteryFlag & NO_BATTERY == 0 && !unknown).then_some(Power {
        percent: status.BatteryLifePercent,
        plugged: status.ACLineStatus == 1,
    })
}
