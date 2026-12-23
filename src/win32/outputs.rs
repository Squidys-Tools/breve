//! The sound outputs (render endpoints), for the sound switcher. A thread of its own lists the ones
//! that are on, hears them come, go and change places (`IMMNotificationClient`), and makes another
//! the default. Windows documents no way to do that last part: like every switcher, this asks
//! `IPolicyConfig`, the object its own sound settings use. Should it ever be refused, those settings
//! open instead. Nothing polls.

use std::path::Path;
use std::sync::{OnceLock, mpsc};

use windows::Win32::Devices::Properties::DEVPKEY_Device_DeviceDesc;
use windows::Win32::Foundation::{DEVPROPKEY, PROPERTYKEY};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    DEVICE_STATE, DEVICE_STATE_ACTIVE, DigitalAudioDisplayDevice, EDataFlow, ERole, Headphones,
    Headset, IMMDevice, IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl,
    MMDeviceEnumerator, PKEY_AudioEndpoint_FormFactor, eCommunications, eConsole, eMultimedia,
    eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoTaskMemFree, STGM_READ,
};
use windows::Win32::System::Variant::VT_CLSID;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::core::{
    GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, PCWSTR, PWSTR, implement, interface,
};

use super::{bluetooth, shell};
use crate::headset;
use crate::log::LogErr;
use model::outputs::{Kind, Output};

/// The sound card's or adapter's name, "Realtek(R) Audio" beside the endpoint's "Speakers".
const ADAPTER: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x026e516e_b814_414b_83cd_856d6fef4822),
    pid: 2,
};
const SETTINGS: &str = "ms-settings:sound";

const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// Undocumented, and the same since Windows 7. Only the eleventh method is called; the ten before
/// it hold its place in the table, and don't have their real arguments.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn get_mix_format(&self) -> HRESULT;
    fn get_device_format(&self) -> HRESULT;
    fn reset_device_format(&self) -> HRESULT;
    fn set_device_format(&self) -> HRESULT;
    fn get_processing_period(&self) -> HRESULT;
    fn set_processing_period(&self) -> HRESULT;
    fn get_share_mode(&self) -> HRESULT;
    fn set_share_mode(&self) -> HRESULT;
    fn get_property_value(&self) -> HRESULT;
    fn set_property_value(&self) -> HRESULT;
    fn set_default_endpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}

/// What the switcher hears of the outputs.
pub enum Heard {
    /// The outputs that are on, and the id of the one playing.
    Listed(Vec<Output>, Option<String>),
    /// The one playing is at this volume (0 to 1).
    Level { level: f32, muted: bool },
}

enum Ask {
    List,
    Play(String),
    Level,
}

static ASKS: OnceLock<mpsc::Sender<Ask>> = OnceLock::new();

/// Windows calls it on threads of its own, which must not wait: each call only asks for a new list.
#[implement(IMMNotificationClient)]
struct Client;

impl IMMNotificationClient_Impl for Client_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows::core::Result<()> {
        ask(Ask::List);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        role: ERole,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        if flow == eRender && role == eMultimedia {
            ask(Ask::List);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}

/// Start the thread that lists and switches the outputs, and report what it finds.
pub fn watch(report: impl Fn(Heard) + Send + 'static) {
    let (asks, asked) = mpsc::channel();
    ASKS.set(asks).ok();
    let spawned = std::thread::Builder::new()
        .name("breve-outputs".into())
        .spawn(move || super::with_com(COINIT_MULTITHREADED, || run(&asked, &report)));
    if let Err(err) = spawned {
        eprintln!("breve: no sound switcher: {err}");
    }
    ask(Ask::List);
}

fn ask(ask: Ask) {
    if let Some(asks) = ASKS.get() {
        asks.send(ask).log_err();
    }
}

/// Play every app's sound on the output `id`, calls too.
pub fn play(id: String) {
    ask(Ask::Play(id));
}

/// Report the volume of the output playing.
pub fn ask_level() {
    ask(Ask::Level);
}

fn run(asked: &mpsc::Receiver<Ask>, report: &impl Fn(Heard)) {
    // SAFETY: COM is set up on this thread for its whole life; the client stays registered for it.
    let devices = unsafe {
        CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL).and_then(
            |devices| {
                let client: IMMNotificationClient = Client.into();
                devices.RegisterEndpointNotificationCallback(&client)?;
                Ok((devices, client))
            },
        )
    };
    let (devices, _client) = match devices {
        Ok(devices) => devices,
        Err(err) => return eprintln!("breve: no sound switcher: {err}"),
    };
    let level = || {
        // SAFETY: COM calls on the thread that made `devices`.
        if let Some((level, muted)) = unsafe { level(&devices) }.log_err() {
            report(Heard::Level { level, muted });
        }
    };
    let mut waiting = None;
    while let Some(next) = waiting.take().or_else(|| asked.recv().ok()) {
        match next {
            // A device coming or going is several calls: one listing answers them all.
            Ask::List => {
                waiting = asked.try_iter().find(|ask| match ask {
                    Ask::List => false,
                    Ask::Play(_) | Ask::Level => true,
                });
            }
            Ask::Play(id) => {
                // SAFETY: as above.
                if let Err(err) = unsafe { make_default(&id) } {
                    crate::log(&format!("couldn't play on {id}: {err}"));
                    if !shell::open_path(Path::new(SETTINGS)) {
                        crate::log("couldn't open the sound settings");
                    }
                }
                level();
            }
            Ask::Level => {
                level();
                continue;
            }
        }
        // SAFETY: as above.
        if let Some((outputs, playing)) = unsafe { list(&devices) }.log_err() {
            report(Heard::Listed(outputs, playing));
        }
    }
}

/// Windows keeps a default for sounds, for media and for calls: all three move.
unsafe fn make_default(id: &str) -> windows::core::Result<()> {
    unsafe {
        let policy: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)?;
        let id = HSTRING::from(id);
        for role in [eConsole, eMultimedia, eCommunications] {
            policy
                .set_default_endpoint(PCWSTR(id.as_ptr()), role)
                .ok()?;
        }
    }
    Ok(())
}

unsafe fn level(devices: &IMMDeviceEnumerator) -> windows::core::Result<(f32, bool)> {
    unsafe {
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
        Ok((
            volume.GetMasterVolumeLevelScalar()?,
            volume.GetMute()?.as_bool(),
        ))
    }
}

type Listed = (Vec<Output>, Option<String>);

unsafe fn list(devices: &IMMDeviceEnumerator) -> windows::core::Result<Listed> {
    unsafe {
        let endpoints = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let outputs = (0..endpoints.GetCount()?)
            .filter_map(|at| {
                endpoints
                    .Item(at)
                    .and_then(|device| read(&device))
                    .log_err()
            })
            .collect();
        let playing = (devices.GetDefaultAudioEndpoint(eRender, eMultimedia).ok())
            .and_then(|device| device.GetId().ok())
            .map(|id| take(id));
        Ok((outputs, playing))
    }
}

unsafe fn read(device: &IMMDevice) -> windows::core::Result<Output> {
    unsafe {
        let id = take(device.GetId()?);
        let properties = device.OpenPropertyStore(STGM_READ)?;
        let text = |key: &PROPERTYKEY| {
            (properties.GetValue(key))
                .map(|value| value.to_string())
                .unwrap_or_default()
        };
        let (mut name, adapter) = (text(&key(&DEVPKEY_Device_DeviceDesc)), text(&ADAPTER));
        let factor = (properties.GetValue(&PKEY_AudioEndpoint_FormFactor).ok())
            .and_then(|value| u32::try_from(&value).ok());
        let mut kind = kind(factor);
        let mut battery = None;
        if let Some(found) = container(&properties).and_then(bluetooth::in_container) {
            let known = headset::catalog().identify(&found.identity);
            kind = known.form.into();
            battery = found.battery;
            if !found.identity.name.is_empty() {
                name = found.identity.name;
            }
        }
        if name.is_empty() {
            name.clone_from(&adapter);
        }
        Ok(Output {
            id,
            name,
            adapter,
            kind,
            battery,
        })
    }
}

fn kind(factor: Option<u32>) -> Kind {
    let is = |form: i32| factor == u32::try_from(form).ok();
    if is(Headphones.0) || is(Headset.0) {
        Kind::Headphones
    } else if is(DigitalAudioDisplayDevice.0) {
        Kind::Screen
    } else {
        Kind::Speaker
    }
}

/// The physical device the endpoint is part of, by which its Bluetooth side is found.
unsafe fn container(properties: &IPropertyStore) -> Option<GUID> {
    let key = PROPERTYKEY {
        fmtid: bluetooth::CONTAINER,
        pid: 2,
    };
    unsafe {
        let value = properties.GetValue(&key).ok()?;
        (value.vt() == VT_CLSID).then(|| *value.Anonymous.Anonymous.Anonymous.puuid)
    }
}

fn key(key: &DEVPROPKEY) -> PROPERTYKEY {
    PROPERTYKEY {
        fmtid: key.fmtid,
        pid: key.pid,
    }
}

/// The string, and its memory given back.
unsafe fn take(text: PWSTR) -> String {
    unsafe {
        let owned = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0 as *const _));
        owned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows still has the undocumented object, and its eleventh method still takes an output:
    /// told of one that isn't there, it says so.
    #[test]
    fn windows_still_answers_for_the_default_output() {
        super::super::with_com(COINIT_MULTITHREADED, || {
            // SAFETY: COM is set up here, and no such output exists to be switched to.
            unsafe {
                let made = CoCreateInstance::<_, IPolicyConfig>(&POLICY_CONFIG, None, CLSCTX_ALL);
                assert!(made.is_ok(), "{made:?}");
                assert!(make_default("no such output").is_err());
            }
        });
    }

    #[test]
    fn a_form_factor_picks_the_glyph() {
        assert_eq!(kind(Some(Headphones.0 as u32)), Kind::Headphones);
        assert_eq!(kind(Some(DigitalAudioDisplayDevice.0 as u32)), Kind::Screen);
        assert_eq!(kind(None), Kind::Speaker);
    }
}
