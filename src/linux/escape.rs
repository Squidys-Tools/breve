//! Escape folding the island while it has no focus. Needs a way in on Linux; nothing yet.

pub fn presses() -> async_channel::Receiver<()> {
    async_channel::bounded(1).1
}

pub fn take(_on: bool) {}
