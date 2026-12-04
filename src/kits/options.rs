//! Where each kit's options are kept: a value per kit, named by its id, under
//! `HKCU\Software\topsy\Droplets`, their first name. Only what differs from the defaults is written, and a kit
//! left at them has no value at all.

use super::Entry;
use crate::autostart::RegString;
use model::kit_options::Values;

const KEY: &str = r"Software\topsy\Droplets";

/// Kit `entry`'s options as saved, or its defaults.
pub(crate) fn saved(entry: &Entry) -> Values {
    match RegString::new(KEY, entry.id).value() {
        Some(saved) => Values::parse(&saved, entry.options),
        None => Values::defaults(entry.options),
    }
}

pub(crate) fn save(entry: &Entry, values: &Values) -> windows::core::Result<()> {
    let setting = RegString::new(KEY, entry.id);
    match values.serialize() {
        saved if saved.is_empty() => setting.remove(),
        saved => setting.set(&saved),
    }
}
