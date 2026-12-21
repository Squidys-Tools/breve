//! The "Open on hover" setting: whether the cursor resting on the top edge opens the notch, or only
//! brings down the small peek to click. A value under `HKCU\Software\breve`, absent for the default:
//! it opens.

use crate::autostart::RegString;

const REVEAL: RegString<'static> = RegString::new(r"Software\breve", "Reveal");

pub fn opens_on_hover() -> bool {
    REVEAL.value().as_deref() != Some("peek")
}

pub fn set_opens_on_hover(on: bool) -> crate::os::Result<()> {
    if on {
        REVEAL.remove()
    } else {
        REVEAL.set("peek")
    }
}
