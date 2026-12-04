//! Which of the exe's icons shows (`model::icon_choice`), kept in step everywhere the app puts
//! one: the tray icon, the Start shortcut and Installed apps, and Send to. Explorer shows the
//! exe file itself with its first icon whatever is chosen. On Auto, the tray thread calls
//! [`show`] again when the taskbar's theme changes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use gpui::RenderImage;
use image::{Frame, RgbaImage};
use model::icon_choice::Choice;

use crate::autostart::RegString;
use crate::win32::{sendto, user_dword};
use crate::{install, tray, update};

type CachedIcons = Mutex<HashMap<(u16, u32), Arc<RenderImage>>>;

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

// The taskbar follows the system theme, not the apps' one.
fn light_taskbar() -> bool {
    user_dword(PERSONALIZE, "SystemUsesLightTheme") == Some(1)
}

/// The icon resource to show now.
pub fn resource() -> u16 {
    choice().resource(update::STAMP.is_some(), light_taskbar())
}

/// The chosen icon as GPUI pixels, `side` physical pixels square.
pub fn render_image(side: u32) -> Option<Arc<RenderImage>> {
    static IMAGES: OnceLock<CachedIcons> = OnceLock::new();
    let choice = choice();
    let light_taskbar = light_taskbar();
    let resource = choice.resource(update::STAMP.is_some(), light_taskbar);
    let key = (resource, side);
    let cache = IMAGES.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(image) = cache.lock().ok()?.get(&key) {
        return Some(Arc::clone(image));
    }
    let style = choice.style(update::STAMP.is_some(), light_taskbar);
    let pixels = model::app_icon::app_icon(style, side as usize);
    let image = Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::from_raw(
        side, side, pixels,
    )?)]));
    cache.lock().ok()?.insert(key, Arc::clone(&image));
    Some(image)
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
