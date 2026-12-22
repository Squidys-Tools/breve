//! What the file rows and the preview show of the files themselves: their icons, and the selected
//! one's picture, text or contents. Read on one thread, the preview first; a new wish list takes
//! the place of the old one, so going down a long list reads only what is still on screen.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use gpui::{Context, RenderImage};

use crate::log::LogErr;
use crate::transform::pdf;
use crate::{icon, os};
use model::launcher::files::text;
use model::transform::Kind;

/// What of a text file is read, and of that shown.
const READ: u64 = 64 * 1024;
const LINES: usize = 60;
/// Of a folder's contents, what fits the preview.
const LISTED: usize = 11;

/// A picture to look up, by the key files with the same icon share.
struct Icon {
    key: String,
    path: PathBuf,
    is_folder: bool,
    size: i32,
}

struct Preview {
    path: PathBuf,
    is_folder: bool,
    size: i32,
}

/// What the reading thread is still to do.
#[derive(Default)]
struct Wishes {
    preview: Option<Preview>,
    icons: Vec<Icon>,
    is_reading: bool,
}

/// The selected file, looked into.
pub(super) struct Shown {
    pub path: PathBuf,
    pub body: Body,
    /// In bytes; None for a folder.
    pub size: Option<u64>,
    /// In seconds since 1970.
    pub modified: Option<u64>,
}

pub(super) enum Body {
    /// A picture of it: the image itself, a page of the document, a frame of the video.
    Picture(Arc<RenderImage>),
    Text(String),
    /// Its first files and folders by name, those being folders marked, and how many more it has.
    Folder(Vec<(String, bool)>, usize),
    /// Nothing to show of it but its icon.
    Icon(Option<Arc<RenderImage>>),
    /// Deleted, or on a drive that isn't there now.
    Gone,
}

enum Got {
    Icon(String, Option<Arc<RenderImage>>),
    Shown(Box<Shown>),
}

#[derive(Default)]
pub(in crate::launcher) struct Looks {
    icons: HashMap<String, Option<Arc<RenderImage>>>,
    shown: Option<Box<Shown>>,
    wishes: Arc<Mutex<Wishes>>,
}

impl Looks {
    pub fn icon(&self, path: &Path, is_folder: bool) -> Option<Arc<RenderImage>> {
        let key = os::thumbnail::icon_key(path, is_folder);
        self.icons.get(&key)?.clone()
    }

    /// The preview of `path`, once it is read.
    pub(super) fn shown(&self, path: &Path) -> Option<&Shown> {
        self.shown.as_deref().filter(|shown| shown.path == path)
    }

    /// Read the icons of `files`, `icon` physical pixels square, and the preview of one, in place
    /// of whatever was asked for before and isn't read yet.
    pub fn want<V: 'static>(
        &mut self,
        files: impl IntoIterator<Item = (PathBuf, bool)>,
        icon: i32,
        preview: Option<(PathBuf, bool, i32)>,
        cx: &mut Context<V>,
        looks: fn(&mut V) -> &mut Looks,
    ) {
        let mut icons: Vec<Icon> = Vec::new();
        for (path, is_folder) in files {
            let key = os::thumbnail::icon_key(&path, is_folder);
            if !self.icons.contains_key(&key) && !icons.iter().any(|icon| icon.key == key) {
                icons.push(Icon {
                    key,
                    path,
                    is_folder,
                    size: icon,
                });
            }
        }
        let preview = preview
            .filter(|(path, _, _)| self.shown(path).is_none())
            .map(|(path, is_folder, size)| Preview {
                path,
                is_folder,
                size,
            });
        let mut wishes = self.wishes.lock().unwrap_or_else(|err| err.into_inner());
        wishes.icons = icons;
        // Read from the end.
        wishes.icons.reverse();
        wishes.preview = preview;
        if wishes.is_reading || (wishes.icons.is_empty() && wishes.preview.is_none()) {
            return;
        }
        let (sender, receiver) = async_channel::unbounded();
        let shared = self.wishes.clone();
        let started = std::thread::Builder::new()
            .name("breve-file-looks".into())
            .spawn(move || os::with_mta(|| read(&shared, &sender)));
        if started.log_err().is_none() {
            return;
        }
        wishes.is_reading = true;
        drop(wishes);
        cx.spawn(async move |this, cx| {
            while let Ok(got) = receiver.recv().await {
                let updated = this.update(cx, |this, cx| {
                    let looks = looks(this);
                    match got {
                        Got::Icon(key, image) => {
                            looks.icons.insert(key, image);
                        }
                        Got::Shown(shown) => {
                            let old = looks.shown.replace(shown).map(|shown| shown.body);
                            // The window would keep every picture gone past.
                            if let Some(Body::Picture(old)) = old {
                                icon::forget(vec![old], cx);
                            }
                        }
                    }
                    cx.notify();
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }
}

fn read(wishes: &Mutex<Wishes>, sender: &async_channel::Sender<Got>) {
    loop {
        let (preview, icon) = {
            let mut wishes = wishes.lock().unwrap_or_else(|err| err.into_inner());
            let preview = wishes.preview.take();
            let icon = match &preview {
                Some(_) => None,
                None => wishes.icons.pop(),
            };
            if preview.is_none() && icon.is_none() {
                wishes.is_reading = false;
                return;
            }
            (preview, icon)
        };
        let got = match (preview, icon) {
            (Some(preview), _) => {
                let shown = look_into(&preview);
                if matches!(shown.body, Body::Icon(_)) && Kind::of(&preview.path) == Kind::Pdf {
                    fetch_renderer(preview, sender.clone());
                }
                Got::Shown(Box::new(shown))
            }
            (None, Some(icon)) => {
                let image = os::thumbnail::icon(&icon.path, icon.is_folder, icon.size);
                Got::Icon(icon.key, image.map(icon::render))
            }
            (None, None) => return,
        };
        if sender.send_blocking(got).is_err() {
            // The launcher closed.
            let mut wishes = wishes.lock().unwrap_or_else(|err| err.into_inner());
            *wishes = Wishes::default();
            return;
        }
    }
}

/// PDFs are drawn by pdfium, fetched the first time one is looked at: then it is shown again.
fn fetch_renderer(preview: Preview, sender: async_channel::Sender<Got>) {
    if pdf::has_renderer() {
        return;
    }
    let fetch = move || {
        pdf::ensure_renderer();
        if pdf::has_renderer() {
            // Closed since, the launcher has nothing to show it in.
            sender
                .send_blocking(Got::Shown(Box::new(look_into(&preview))))
                .ok();
        }
    };
    std::thread::Builder::new()
        .name("breve-pdfium".into())
        .spawn(fetch)
        .log_err();
}

fn look_into(preview: &Preview) -> Shown {
    let path = &preview.path;
    let Ok(facts) = path.metadata() else {
        return Shown {
            path: path.clone(),
            body: Body::Gone,
            size: None,
            modified: None,
        };
    };
    let modified = facts.modified().ok();
    let icon = || Body::Icon(os::thumbnail::icon(path, preview.is_folder, 128).map(icon::render));
    let body = if facts.is_dir() {
        contents(path).unwrap_or_else(icon)
    } else if !facts.is_file() || !os::is_here(&facts) {
        icon()
    } else {
        let picture = || {
            let page = match Kind::of(path) {
                Kind::Pdf => pdf::first_page(path, preview.size),
                Kind::Image | Kind::Video | Kind::Audio | Kind::Other => None,
            };
            let drawn = page.or_else(|| os::thumbnail::picture(path, preview.size));
            drawn.map(|drawn| Body::Picture(icon::render(drawn)))
        };
        match Kind::of(path) {
            Kind::Image | Kind::Pdf | Kind::Video => picture().unwrap_or_else(icon),
            Kind::Audio | Kind::Other => (start_of(path, facts.len()))
                .map(Body::Text)
                .or_else(picture)
                .unwrap_or_else(icon),
        }
    };
    Shown {
        path: path.clone(),
        body,
        size: facts.is_file().then_some(facts.len()),
        modified: modified
            .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
            .map(|since| since.as_secs()),
    }
}

/// The start of a text file; None for one that isn't text, or is empty.
fn start_of(path: &Path, size: u64) -> Option<String> {
    let mut bytes = Vec::new();
    let mut file = std::fs::File::open(path).ok()?.take(READ);
    file.read_to_end(&mut bytes).ok()?;
    text(&bytes, size <= READ, LINES).filter(|text| !text.trim().is_empty())
}

fn contents(folder: &Path) -> Option<Body> {
    let mut inside: Vec<(String, bool)> = (std::fs::read_dir(folder).ok()?.flatten())
        .map(|entry| {
            let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            (entry.file_name().to_string_lossy().into_owned(), is_folder)
        })
        .filter(|(name, _)| !name.starts_with('.'))
        .collect();
    inside.sort_by_cached_key(|(name, is_folder)| (!is_folder, name.to_lowercase()));
    let more = inside.len().saturating_sub(LISTED);
    inside.truncate(LISTED);
    Some(Body::Folder(inside, more))
}
