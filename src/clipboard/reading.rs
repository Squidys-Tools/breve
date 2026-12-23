//! Reading the text on copied images, so a search finds them: on this PC, by the reader Copy
//! text uses, once per image. It runs only while the palette is open, newest image first, on a
//! thread of its own.

use std::sync::{Mutex, PoisonError};

use gpui::Context;

use super::Command;
use super::palette::Palette;
use crate::kits::copy_text::text_on;
use crate::log::{LogErr, log};
use crate::os;
use model::clipboard::{Content, Entry};

/// One reader at a time: a palette reopened waits out the image its last one was on.
static READING: Mutex<()> = Mutex::new(());

fn unread(entry: &Entry) -> bool {
    match entry.content {
        Content::Image { .. } => entry.image_text.is_none(),
        Content::Text(_) | Content::Files(_) => false,
    }
}

impl Palette {
    pub(super) fn read_images(&mut self, cx: &mut Context<Self>) {
        if !self.entries.iter().any(unread) {
            return;
        }
        let (alive, done) = async_channel::bounded::<()>(1);
        std::thread::Builder::new()
            .name("breve-clipboard-read".into())
            .spawn(move || os::with_mta(|| read(&alive)))
            .log_err();
        self.reading = Some(cx.spawn(async move |this, cx| {
            // Nothing is sent: it closes when the reader is through.
            done.recv().await.ok();
            this.update(cx, |palette, cx| {
                palette.reading = None;
                cx.notify();
            })
            .log_err();
        }));
    }
}

/// Read each unread image, until the palette that asked (the other end of `alive`) is gone.
fn read(alive: &async_channel::Sender<()>) {
    let _one = READING.lock().unwrap_or_else(PoisonError::into_inner);
    // With no reader (no Tesseract yet) they stay unread, for when there is one.
    if let Err(why) = os::ocr::check() {
        log(&format!("clipboard can't read images: {why}"));
        return;
    }
    for entry in super::entries().iter().filter(|entry| unread(entry)) {
        if alive.is_closed() {
            return;
        }
        let Some(path) = super::image_path(entry.id) else {
            return;
        };
        match text_on(&path, true) {
            Ok(text) => super::send(Command::ImageText(entry.id, text.unwrap_or_default())),
            Err(why) => log(&format!("clipboard could not read {}: {why}", entry.id)),
        }
    }
}
