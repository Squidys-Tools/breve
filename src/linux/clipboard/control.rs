//! The clipboard's two protocols: `ext-data-control`, and `wlr-data-control`, which it was made
//! from and which older compositors have instead. They differ only in their names.

use std::fs::File;
use std::io::Write;
use std::os::fd::BorrowedFd;
use std::sync::{Arc, Mutex};

use wayland_client::globals::GlobalList;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self as ext_device, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_offer_v1::{self as ext_offer, ExtDataControlOfferV1},
    ext_data_control_source_v1::{self as ext_source, ExtDataControlSourceV1},
};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1::{self as wlr_device, ZwlrDataControlDeviceV1},
    zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
    zwlr_data_control_offer_v1::{self as wlr_offer, ZwlrDataControlOfferV1},
    zwlr_data_control_source_v1::{self as wlr_source, ZwlrDataControlSourceV1},
};

use super::State;
use crate::log::LogErr;

/// The types an offer comes in, as the compositor announces them.
#[derive(Default)]
struct Mimes(Mutex<Vec<String>>);

/// The clipboard, to be told of and to own.
pub(super) enum Control {
    Ext(ExtDataControlManagerV1, ExtDataControlDeviceV1),
    Wlr(ZwlrDataControlManagerV1, ZwlrDataControlDeviceV1),
}

/// What is on the clipboard.
pub(super) enum Offer {
    Ext(ExtDataControlOfferV1),
    Wlr(ZwlrDataControlOfferV1),
}

impl Control {
    pub fn bind(globals: &GlobalList, seat: &WlSeat, queue: &QueueHandle<State>) -> Option<Self> {
        if let Ok(manager) = globals.bind::<ExtDataControlManagerV1, _, _>(queue, 1..=1, ()) {
            let device = manager.get_data_device(seat, queue, ());
            return Some(Self::Ext(manager, device));
        }
        let manager: ZwlrDataControlManagerV1 = globals.bind(queue, 1..=2, ()).ok()?;
        let device = manager.get_data_device(seat, queue, ());
        Some(Self::Wlr(manager, device))
    }

    /// Own the clipboard, offering `bytes` as each of `mimes`.
    pub fn offer<'a>(
        &self,
        queue: &QueueHandle<State>,
        mimes: impl Iterator<Item = &'a str>,
        bytes: Vec<u8>,
    ) {
        let bytes = Arc::new(bytes);
        match self {
            Self::Ext(manager, device) => {
                let source = manager.create_data_source(queue, bytes);
                mimes.for_each(|mime| source.offer(mime.to_owned()));
                device.set_selection(Some(&source));
            }
            Self::Wlr(manager, device) => {
                let source = manager.create_data_source(queue, bytes);
                mimes.for_each(|mime| source.offer(mime.to_owned()));
                device.set_selection(Some(&source));
            }
        }
    }
}

impl Offer {
    pub fn mimes(&self) -> Vec<String> {
        let mimes = match self {
            Self::Ext(offer) => offer.data::<Mimes>(),
            Self::Wlr(offer) => offer.data::<Mimes>(),
        };
        mimes.map_or_else(Vec::new, |mimes| {
            mimes.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
        })
    }

    /// Have the copying app write `mime` to `into`.
    pub fn receive(&self, mime: &str, into: BorrowedFd) {
        match self {
            Self::Ext(offer) => offer.receive(mime.to_owned(), into),
            Self::Wlr(offer) => offer.receive(mime.to_owned(), into),
        }
    }

    pub fn destroy(&self) {
        match self {
            Self::Ext(offer) => offer.destroy(),
            Self::Wlr(offer) => offer.destroy(),
        }
    }
}

/// Hear one of the protocols.
macro_rules! hear {
    (
        $name:ident, $manager:ident,
        $device:ident, $device_events:ident,
        $offer:ident, $offer_events:ident,
        $source:ident, $source_events:ident
    ) => {
        impl Dispatch<$device, ()> for State {
            fn event(
                state: &mut Self,
                _: &$device,
                event: $device_events::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                match event {
                    $device_events::Event::Selection { id } => {
                        if let Some(old) = state.fresh.take() {
                            old.destroy();
                        }
                        state.fresh = id.map(Offer::$name);
                    }
                    $device_events::Event::PrimarySelection { id: Some(offer) } => offer.destroy(),
                    _ => {}
                }
            }

            event_created_child!(State, $device, [
                $device_events::EVT_DATA_OFFER_OPCODE => ($offer, Mimes::default())
            ]);
        }

        impl Dispatch<$offer, Mimes> for State {
            fn event(
                _: &mut Self,
                _: &$offer,
                event: $offer_events::Event,
                mimes: &Mimes,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let $offer_events::Event::Offer { mime_type } = event {
                    (mimes.0.lock().unwrap_or_else(|e| e.into_inner())).push(mime_type);
                }
            }
        }

        impl Dispatch<$source, Arc<Vec<u8>>> for State {
            fn event(
                _: &mut Self,
                source: &$source,
                event: $source_events::Event,
                bytes: &Arc<Vec<u8>>,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                match event {
                    $source_events::Event::Send { fd, .. } => {
                        File::from(fd).write_all(bytes).log_err();
                    }
                    $source_events::Event::Cancelled => source.destroy(),
                    _ => {}
                }
            }
        }

        impl Dispatch<$manager, ()> for State {
            fn event(
                _: &mut Self,
                _: &$manager,
                _: <$manager as Proxy>::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
    };
}

hear!(
    Ext,
    ExtDataControlManagerV1,
    ExtDataControlDeviceV1,
    ext_device,
    ExtDataControlOfferV1,
    ext_offer,
    ExtDataControlSourceV1,
    ext_source
);
hear!(
    Wlr,
    ZwlrDataControlManagerV1,
    ZwlrDataControlDeviceV1,
    wlr_device,
    ZwlrDataControlOfferV1,
    wlr_offer,
    ZwlrDataControlSourceV1,
    wlr_source
);
