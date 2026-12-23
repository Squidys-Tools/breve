//! Blip (<https://blip.net>), which has no API: its app takes the files to send on its command line,
//! and hands them to the Blip already running.

use std::path::PathBuf;

use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
use windows::Win32::Storage::Packaging::Appx::GetPackagesByPackageFamily;
use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::{
    AO_NONE, ApplicationActivationManager, IApplicationActivationManager,
};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
use windows::core::{HSTRING, Result, h};

use super::with_sta;
use crate::log::LogErr;
use model::command_line::argument;

/// Blip's Store package, and the app in it. Neither changes from version to version.
const FAMILY: &HSTRING = h!("BlipStudioInc.BlipApp_eydxbjyejh39j");
const APP: &HSTRING = h!("BlipStudioInc.BlipApp_eydxbjyejh39j!Blip");

/// Whether Blip is installed for this user.
pub fn is_installed() -> bool {
    let (mut count, mut length) = (0, 0);
    let status = unsafe { GetPackagesByPackageFamily(FAMILY, &mut count, None, &mut length, None) };
    // With no buffers given, an installed package is one that doesn't fit.
    (status == ERROR_INSUFFICIENT_BUFFER || status == ERROR_SUCCESS) && count > 0
}

/// Hand `paths` to Blip, whose own window asks who gets them.
///
/// Waits for Blip to start and pumps messages meanwhile, so call it from a thread of its own, never
/// the UI thread.
pub fn send(paths: &[PathBuf]) -> Result<()> {
    let files: Vec<String> = (paths.iter())
        .map(|path| argument(&format!("--file={}", path.display())))
        .collect();
    with_sta(|| unsafe {
        let apps: IApplicationActivationManager =
            CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)?;
        // Blip opens its window from a process of its own, which may not come forward unasked.
        AllowSetForegroundWindow(ASFW_ANY).log_err();
        apps.ActivateApplication(APP, &HSTRING::from(files.join(" ")), AO_NONE)?;
        Ok(())
    })
}
