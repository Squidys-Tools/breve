//! Which app each open window belongs to, for the launcher's shortcuts, which bring an app's
//! window forward instead of opening it twice: the program that made it, and the app id the
//! taskbar groups it by where the window or its package states one.

use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HWND, PROPERTYKEY};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
use windows::core::{GUID, PWSTR};

use super::apps::com_string;
use super::switcher;
use crate::log::LogErr;
use model::launcher::running::Open;

/// `PKEY_AppUserModel_ID`: the app id a window states for itself.
const APP_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 5,
};

/// The windows Alt+Tab offers, most recently used first. Asks the shell, so not on the UI thread.
pub fn windows() -> Vec<Open> {
    super::with_sta(|| {
        (switcher::windows().into_iter())
            .map(|window| {
                let hwnd = HWND(window.id as *mut _);
                Open {
                    id: window.id,
                    program: window.exe,
                    app: stated(hwnd).or_else(|| packaged(hwnd)),
                }
            })
            .collect()
    })
}

/// The one of them in front, which was `previous`.
pub fn front(_windows: &[Open], previous: usize) -> Option<usize> {
    Some(previous)
}

pub fn bring_forward(id: usize) {
    switcher::activate(id);
}

/// The id the window states: a Store app's frame, a browser's installed web app.
fn stated(hwnd: HWND) -> Option<String> {
    // SAFETY: the store and the value live for the calls on them; the string is freed by
    // `com_string`.
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        let value = store.GetValue(&APP_ID).ok()?;
        if value.is_empty() {
            return None;
        }
        com_string(PropVariantToStringAlloc(&value).ok()?)
    }
}

/// The id of the package the window's process is from.
fn packaged(hwnd: HWND) -> Option<String> {
    let mut pid = 0;
    // SAFETY: a plain query, then a handle closed before returning and a buffer that outlives the
    // call, whose length counts the NUL it ends with.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 256];
        let mut length = buffer.len() as u32;
        let read =
            GetApplicationUserModelId(process, &mut length, Some(PWSTR(buffer.as_mut_ptr())));
        CloseHandle(process).log_err();
        (read == ERROR_SUCCESS)
            .then(|| String::from_utf16_lossy(&buffer[..(length as usize).saturating_sub(1)]))
    }
}
