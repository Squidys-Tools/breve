//! Which of the exe's icons shows (`model::icon_choice`), kept in step everywhere the app puts
//! one: the tray icon, the Start shortcut and Installed apps, and Send to. Explorer shows the
//! exe file itself with its first icon whatever is chosen. On Auto, the tray thread calls
//! [`show`] again when the taskbar's theme changes.

use model::icon_choice::Choice;

use crate::autostart::RegString;
use crate::win32::{sendto, user_dword};
use crate::{install, tray, update};

const CHOICE: RegString<'static> = RegString::new(r"Software\topsy", "Icon");
const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

pub fn choice() -> Choice {
    Choice::parse(CHOICE.value().as_deref())
}

pub fn set_choice(choice: Choice) -> windows::core::Result<()> {
    match choice.saved() {
        Some(saved) => CHOICE.set(saved)?,
        None => CHOICE.remove()?,
    }
    show();
    Ok(())
}

/// The icon resource to show now.
pub fn resource() -> u16 {
    // The taskbar follows the system theme, not the apps' one.
    let light_taskbar = user_dword(PERSONALIZE, "SystemUsesLightTheme") == Some(1);
    choice().resource(update::STAMP.is_some(), light_taskbar)
}

/// Show the icon now chosen everywhere.
pub fn show() {
    let icon = resource();
    tray::set_icon(icon);
    if let Ok(exe) = std::env::current_exe() {
        install::show_icon(&exe, icon);
        sendto::show_icon(&exe, icon);
    }
}
