//! Windows' notifications, read through `UserNotificationListener`. Its change event needs
//! package identity, which topsy doesn't have, so a thread instead waits on the folder holding
//! the notification database: Windows writes it whenever a notification arrives or goes. Once a
//! burst of writes settles, the list is read again. Between changes nothing runs.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui::RenderImage;
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FindCloseChangeNotification,
    FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows::Win32::System::Com::COINIT_MULTITHREADED;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RegCloseKey,
    RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects};
use windows::Win32::UI::Shell::{QUNS_ACCEPTS_NOTIFICATIONS, SHQueryUserNotificationState};
use windows::core::{HSTRING, PWSTR};

use crate::icon;
use crate::log::LogErr;
use crate::win32::{shell, with_com};
use model::notifications::{Notice, do_not_disturb};

/// Writes come in bursts; the list is read once they have been quiet this long.
const SETTLE: Duration = Duration::from_millis(250);
/// App icons, in physical pixels.
const ICON: i32 = 64;

pub enum Event {
    /// The whole list, as read at `now` (ticks since 1601), with each app's icon.
    List {
        notices: Vec<Notice>,
        icons: HashMap<String, Arc<RenderImage>>,
        now: i64,
    },
    /// Windows doesn't let topsy read notifications.
    Denied,
}

/// An event handle another thread may set.
struct Signal(HANDLE);

// SAFETY: an event handle is a kernel object any thread may set or wait on.
unsafe impl Send for Signal {}
unsafe impl Sync for Signal {}

impl Drop for Signal {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) }.log_err();
    }
}

/// The watching thread; dropping this stops it.
pub struct Watch(Arc<Signal>);

impl Watch {
    pub fn start(events: async_channel::Sender<Event>) -> Option<Self> {
        let stop = match unsafe { CreateEventW(None, true, false, None) } {
            Ok(handle) => Arc::new(Signal(handle)),
            Err(err) => {
                eprintln!("topsy: no notifications: {err}");
                return None;
            }
        };
        let own = Arc::clone(&stop);
        let spawned = std::thread::Builder::new()
            .name("topsy-notifications".into())
            .spawn(move || with_com(COINIT_MULTITHREADED, || run(&own, &events)));
        if let Err(err) = spawned {
            eprintln!("topsy: no notifications: {err}");
            return None;
        }
        Some(Watch(stop))
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        unsafe { SetEvent(self.0.0) }.log_err();
    }
}

fn run(stop: &Signal, events: &async_channel::Sender<Event>) {
    let listener = match listener() {
        Ok(listener) => listener,
        Err(err) => {
            crate::log(&format!("notifications: {err}"));
            events.send_blocking(Event::Denied).log_err();
            return;
        }
    };
    let Some(folder) = database_folder() else {
        return crate::log("notifications: no database folder");
    };
    let change = unsafe {
        FindFirstChangeNotificationW(
            &HSTRING::from(folder.as_os_str()),
            false,
            FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE,
        )
    };
    let change = match change {
        Ok(change) => change,
        Err(err) => return crate::log(&format!("notifications: can't watch {folder:?}: {err}")),
    };
    let mut icons = HashMap::new();
    loop {
        if events.send_blocking(read(&listener, &mut icons)).is_err() {
            break;
        }
        // Wait for a write, then for the burst to settle.
        let handles = [stop.0, change];
        let mut wait = INFINITE;
        let stopped = loop {
            match unsafe { WaitForMultipleObjects(&handles, false, wait) } {
                WAIT_OBJECT_0 => break true,
                WAIT_TIMEOUT => break false,
                result if result.0 == WAIT_OBJECT_0.0 + 1 => {
                    if let Err(err) = unsafe { FindNextChangeNotification(change) } {
                        crate::log(&format!("notifications: {err}"));
                        break true;
                    }
                    wait = SETTLE.as_millis() as u32;
                }
                _ => break true,
            }
        };
        if stopped {
            break;
        }
    }
    unsafe { FindCloseChangeNotification(change) }.log_err();
}

fn listener() -> windows::core::Result<UserNotificationListener> {
    let listener = UserNotificationListener::Current()?;
    let mut status = listener.GetAccessStatus()?;
    if status == UserNotificationListenerAccessStatus::Unspecified {
        status = listener.RequestAccessAsync()?.join()?;
    }
    match status {
        UserNotificationListenerAccessStatus::Allowed => Ok(listener),
        _ => Err(windows::core::Error::from_hresult(
            windows::Win32::Foundation::E_ACCESSDENIED,
        )),
    }
}

/// `%LOCALAPPDATA%\Microsoft\Windows\Notifications`, where `wpndatabase.db` lives.
fn database_folder() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let folder = Path::new(&local).join(r"Microsoft\Windows\Notifications");
    folder.is_dir().then_some(folder)
}

/// Read every toast, keeping the icons of the apps still listed.
fn read(
    listener: &UserNotificationListener,
    icons: &mut HashMap<String, Arc<RenderImage>>,
) -> Event {
    let now = now();
    let list = listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .and_then(|operation| operation.join());
    let notices: Vec<Notice> = match list {
        Ok(list) => {
            let notices: Vec<Notice> = list.into_iter().filter_map(|n| notice(&n)).collect();
            crate::log(&format!("notifications: read {}", notices.len()));
            notices
        }
        Err(err) => {
            crate::log(&format!("notifications: {err}"));
            Vec::new()
        }
    };
    icons.retain(|app, _| notices.iter().any(|n| &n.app_id == app));
    for notice in &notices {
        if !icons.contains_key(&notice.app_id) {
            let path = format!(r"shell:AppsFolder\{}", notice.app_id);
            if let Some(picture) = icon::load(Path::new(&path), ICON) {
                icons.insert(notice.app_id.clone(), picture);
            }
        }
    }
    Event::List {
        notices,
        icons: icons.clone(),
        now,
    }
}

fn notice(notification: &UserNotification) -> Option<Notice> {
    let id = notification.Id().ok()?;
    let info = notification.AppInfo().ok()?;
    let app_id = info.AppUserModelId().ok()?.to_string();
    let app = (info.DisplayInfo().and_then(|d| d.DisplayName()))
        .map(|name| name.to_string())
        .unwrap_or_default();
    let binding = (notification.Notification().and_then(|n| n.Visual()))
        .and_then(|visual| visual.GetBinding(&KnownNotificationBindings::ToastGeneric()?))
        .ok()?;
    let texts: Vec<String> = (binding.GetTextElements().ok()?.into_iter())
        .filter_map(|text| text.Text().ok().map(|t| t.to_string()))
        .collect();
    let at = notification.CreationTime().ok()?.UniversalTime;
    Notice::new(id, app_id, app, &texts, at)
}

/// Now, in 100 ns ticks since 1601, the unit notifications are dated in.
pub fn now() -> i64 {
    let ft = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
    (i64::from(ft.dwHighDateTime) << 32) | i64::from(ft.dwLowDateTime)
}

/// Windows would show `app_id`'s banner now: notifications and their banners are on, Do not
/// disturb is off, and nothing runs full screen or presents.
pub fn banners_allowed(app_id: &str) -> bool {
    let settings = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
    if dword(settings, "NOC_GLOBAL_SETTING_TOASTS_ENABLED") == Some(0) || quiet() {
        return false;
    }
    if dword(&format!(r"{settings}\{app_id}"), "ShowBanner") == Some(0) {
        return false;
    }
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|state| state == QUNS_ACCEPTS_NOTIFICATIONS)
}

/// Do not disturb is on. Windows 11 keeps it in CloudStore, under a key named for the account.
fn quiet() -> bool {
    const STORE: &str =
        r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current";
    const SETTING: &str = "windows.data.donotdisturb.quiethourssettings";
    let mut store = HKEY::default();
    let opened = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(STORE),
            None,
            KEY_READ,
            &mut store,
        )
    };
    if opened.is_err() {
        return false;
    }
    let mut name = [0u16; 256];
    let mut quiet = false;
    for index in 0.. {
        let mut length = name.len() as u32;
        let found = unsafe {
            RegEnumKeyExW(
                store,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut length,
                None,
                None,
                None,
                None,
            )
        };
        if found.is_err() {
            break;
        }
        let key = String::from_utf16_lossy(&name[..length as usize]);
        if key.ends_with(&format!("${SETTING}"))
            && let Some(blob) = binary(&format!(r"{STORE}\{key}\{SETTING}"), "Data")
        {
            quiet |= do_not_disturb(&blob);
        }
    }
    #[expect(
        clippy::let_underscore_must_use,
        reason = "closing a key we opened has nothing to report"
    )]
    let _ = unsafe { RegCloseKey(store) };
    quiet
}

fn binary(key: &str, name: &str) -> Option<Vec<u8>> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let mut size = 0u32;
    let read = |data: Option<*mut core::ffi::c_void>, size: &mut u32| unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &key,
            &name,
            RRF_RT_REG_BINARY,
            None,
            data,
            Some(size),
        )
    };
    read(None, &mut size).ok().ok()?;
    let mut data = vec![0u8; size as usize];
    read(Some(data.as_mut_ptr().cast()), &mut size).ok().ok()?;
    data.truncate(size as usize);
    Some(data)
}

fn dword(key: &str, name: &str) -> Option<u32> {
    let mut value = 0u32;
    let mut size = 4u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    Some(value)
}

/// Take one notification out of the Action Center, or all of them, on a thread of its own.
pub fn dismiss(id: Option<u32>) {
    std::thread::spawn(move || {
        with_com(COINIT_MULTITHREADED, || {
            let listener = UserNotificationListener::Current();
            let done = match id {
                Some(id) => listener.and_then(|l| l.RemoveNotification(id)),
                None => listener.and_then(|l| l.ClearNotifications()),
            };
            done.log_err();
        });
    });
}

/// Open the app a notification came from. Pumps messages: on a thread of its own.
pub fn open_app(app_id: String) {
    std::thread::spawn(move || {
        if !shell::open_path(Path::new(&format!(r"shell:AppsFolder\{app_id}"))) {
            crate::log(&format!("notifications: couldn't open {app_id}"));
        }
    });
}

/// Windows' page for letting apps read notifications.
pub fn open_settings() {
    std::thread::spawn(|| {
        let page = Path::new("ms-settings:privacy-notifications");
        if !shell::open_path(page) {
            crate::log("notifications: couldn't open the privacy settings");
        }
    });
}
