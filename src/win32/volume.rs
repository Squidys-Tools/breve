//! The volume keys, taken from Windows so only breve's HUD shows. The keyboard hook (`keys`)
//! swallows VolumeUp, VolumeDown and Mute and hands them to a thread here, which changes the
//! default output device's volume by the device's own step, as Windows does, and reports where
//! it got to.

use std::sync::OnceLock;
use std::sync::mpsc;

use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
};

use crate::log::LogErr;

#[derive(Clone, Copy, Debug)]
enum Key {
    Up,
    Down,
    Mute,
}

static KEYS: OnceLock<mpsc::Sender<Key>> = OnceLock::new();

/// Start the thread that changes the volume; `report` hears the level (0 to 1) and whether it
/// is muted after each key. The keys reach it only while `keys::take_volume` has them.
pub fn start(report: impl Fn(f32, bool) + Send + 'static) {
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("breve-volume".into())
        .spawn(move || {
            // SAFETY: COM for this thread only.
            let devices = unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED).ok().log_err();
                CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
            };
            let devices = match devices {
                Ok(devices) => devices,
                Err(err) => return eprintln!("breve: no volume control: {err}"),
            };
            // Only now does the hook take the keys; without a volume control Windows keeps them.
            KEYS.set(tx).log_err();
            for key in rx {
                // SAFETY: COM calls on the thread that created `devices`.
                match unsafe { press(&devices, key) } {
                    Ok((level, muted)) => report(level, muted),
                    Err(err) => crate::log(&format!("volume {key:?}: {err}")),
                }
            }
        });
    if let Err(err) = spawned {
        eprintln!("breve: no volume control: {err}");
    }
}

/// The device playing now, fetched on each press so a change of output device just works.
unsafe fn press(devices: &IMMDeviceEnumerator, key: Key) -> windows::core::Result<(f32, bool)> {
    unsafe {
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
        let none = std::ptr::null();
        match key {
            // Turning it up or down unmutes, as Windows' own keys do.
            Key::Up => {
                volume.SetMute(false, none)?;
                volume.VolumeStepUp(none)?;
            }
            Key::Down => {
                volume.SetMute(false, none)?;
                volume.VolumeStepDown(none)?;
            }
            Key::Mute => volume.SetMute(!volume.GetMute()?.as_bool(), none)?,
        }
        Ok((
            volume.GetMasterVolumeLevelScalar()?,
            volume.GetMute()?.as_bool(),
        ))
    }
}

/// Whether the hook should swallow `vk`: a volume key, once there is a volume control to step.
/// Held keys repeat their key-down, and each one is a step, as in Windows.
pub(super) fn heard(vk: VIRTUAL_KEY, down: bool) -> bool {
    let key = match vk {
        VK_VOLUME_UP => Key::Up,
        VK_VOLUME_DOWN => Key::Down,
        VK_VOLUME_MUTE => Key::Mute,
        _ => return false,
    };
    let Some(keys) = KEYS.get() else {
        return false;
    };
    if down {
        keys.send(key).log_err();
    }
    true
}
