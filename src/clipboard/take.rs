//! Putting what was chosen back on the clipboard and into the app that was in front: the
//! selected copy, or the marked ones, pasted one after another in the order they were marked.

use std::time::Duration;

use gpui::{Context, Window};

use super::palette::Palette;
use crate::log;
use crate::os::{self, HWND, paste};
use model::clip_batch::{Batch, batches};
use model::clipboard::Entry;

/// How long the app gets to read the clipboard after the keys, before the next takes its place.
const BETWEEN: Duration = Duration::from_millis(300);
const APART: &str = "These can't be copied together";

impl Palette {
    pub(super) fn toggle_mark(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(id) = self.entry(at).map(|e| e.id) else {
            return;
        };
        match self.mark_number(id) {
            Some(number) => {
                self.marked.remove(number - 1);
            }
            None => self.marked.push(id),
        }
        self.note = None;
        cx.notify();
    }

    /// Where `id` comes among the marked, from 1.
    pub(super) fn mark_number(&self, id: u64) -> Option<usize> {
        let at = self.marked.iter().position(|&marked| marked == id)?;
        Some(at + 1)
    }

    /// Put the marked copies, or else the one at `at`, on the clipboard and, with `paste`,
    /// paste them into the app that was in front. The palette closes first, so that app gets
    /// the focus back.
    pub(super) fn take(
        &mut self,
        at: usize,
        paste: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let marked: Vec<&Entry> = (self.marked.iter())
            .filter_map(|&id| self.entries.iter().find(|e| e.id == id))
            .collect();
        match marked.as_slice() {
            [] => {
                if let Some(entry) = self.entry(at).cloned() {
                    self.take_one(entry, paste, window);
                }
            }
            [one] => {
                let entry = (*one).clone();
                self.take_one(entry, paste, window);
            }
            _ => {
                let newline = if cfg!(windows) { "\r\n" } else { "\n" };
                let batches = batches(marked, newline);
                // Only one of them can be on the clipboard at a time.
                if batches.len() > 1 && !(paste && paste::TYPES) {
                    self.note = Some(APART);
                    cx.notify();
                    return;
                }
                self.take_several(batches, paste, window);
            }
        }
    }

    fn take_one(&mut self, entry: Entry, paste: bool, window: &mut Window) {
        let previous = self.previous;
        self.close(window);
        log(&format!("clipboard take {} paste {paste}", entry.id));
        std::thread::spawn(move || {
            let put = super::data(&entry).is_some_and(|data| paste::put(&data));
            let previous = HWND(previous as *mut _);
            if put && paste {
                if !paste::paste_into(previous) {
                    log("clipboard paste skipped: no keys sent");
                }
            } else {
                if !put {
                    eprintln!("breve: could not put clipboard entry {} back", entry.id);
                }
                os::restore_foreground(previous);
            }
        });
    }

    /// Copying them is one copy, which the history keeps; pasting them leaves it as it was.
    fn take_several(&mut self, batches: Vec<Batch>, paste: bool, window: &mut Window) {
        let previous = self.previous;
        self.close(window);
        log(&format!(
            "clipboard take {} batches paste {paste}",
            batches.len()
        ));
        std::thread::spawn(move || {
            let previous = HWND(previous as *mut _);
            for (at, batch) in batches.into_iter().enumerate() {
                if at > 0 {
                    std::thread::sleep(BETWEEN);
                    // The user went elsewhere: don't pull them back to paste the rest.
                    if os::foreground_window() != previous {
                        log("clipboard paste stopped: another window came to the front");
                        return;
                    }
                }
                let data = match batch {
                    Batch::Text(text) => Some(paste::Data::Text(text)),
                    Batch::Files(files) => Some(paste::Data::Files(files)),
                    Batch::Image(id) => super::image_data(id),
                };
                let put = data.is_some_and(|data| {
                    if paste {
                        paste::put_unrecorded(&data)
                    } else {
                        paste::put(&data)
                    }
                });
                if !put {
                    eprintln!("breve: could not put the chosen copies on the clipboard");
                    break;
                }
                if paste && !paste::paste_into(previous) {
                    log("clipboard paste skipped: no keys sent");
                    break;
                }
            }
            if !paste {
                os::restore_foreground(previous);
            }
        });
    }
}
