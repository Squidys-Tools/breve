//! Registry keys under `HKEY_CURRENT_USER`: opening, creating and closing them, so the shell
//! glue elsewhere never holds a raw `HKEY`.

use windows::Win32::Foundation::{ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, REG_OPTION_NON_VOLATILE, REG_SAM_FLAGS, RegCloseKey, RegCreateKeyExW,
    RegOpenKeyExW,
};
use windows::core::{PCWSTR, Result};

use crate::log::LogErr;
use crate::win32::wide;

pub fn check(status: WIN32_ERROR) -> Result<()> {
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(status.into())
    }
}

/// An open registry key, closed on drop.
pub struct Key(pub HKEY);

impl Key {
    pub fn open(path: &str, access: REG_SAM_FLAGS) -> Result<Self> {
        let path = wide(path);
        let mut key = HKEY::default();
        check(unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(path.as_ptr()),
                None,
                access,
                &mut key,
            )
        })?;
        Ok(Self(key))
    }

    /// The key at `path`, made if it isn't there, ready for values of its own.
    pub fn create(path: &str, access: REG_SAM_FLAGS) -> Result<Self> {
        let path = wide(path);
        let mut key = HKEY::default();
        check(unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(path.as_ptr()),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                access,
                None,
                &mut key,
                None,
            )
        })?;
        Ok(Self(key))
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0).ok().log_err();
        }
    }
}
