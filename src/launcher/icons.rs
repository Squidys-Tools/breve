//! App icons for the launcher's rows, extracted by the shell off the UI thread and cached in
//! memory and as PNGs on disk.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use gpui::{Context, RenderImage};
use image::{Frame, RgbaImage};
use windows::Win32::System::Com::COINIT_MULTITHREADED;

use crate::log::LogErr;
use crate::{icon, win32};

/// A row's icon at one physical pixel size.
type Key = (String, u32);
type Batch = (
    Vec<Key>,
    async_channel::Sender<Vec<(Key, Option<Arc<RenderImage>>)>>,
);

/// Batches waiting on the one shell-extraction thread, which stops when they run out.
struct Queue {
    batches: VecDeque<Batch>,
    running: bool,
}

static QUEUE: OnceLock<Mutex<Queue>> = OnceLock::new();

fn queue() -> &'static Mutex<Queue> {
    QUEUE.get_or_init(|| {
        Mutex::new(Queue {
            batches: VecDeque::new(),
            running: false,
        })
    })
}

/// Icons found so far; `asked` also marks the ones in flight.
#[derive(Default)]
pub(crate) struct Icons {
    loaded: HashMap<Key, Arc<RenderImage>>,
    asked: HashSet<Key>,
}

impl Icons {
    /// The icon if ready; None means draw a placeholder.
    pub(crate) fn get(&self, id: &str, px: u32) -> Option<Arc<RenderImage>> {
        self.loaded.get(&(id.to_string(), px)).cloned()
    }

    /// Ask for icons not yet loaded (disk cache first, then the shell) on a worker thread;
    /// the view is notified once per batch as they arrive. Wanting an id already loaded or in
    /// flight does nothing.
    pub(crate) fn fetch<V: 'static>(
        &mut self,
        ids: Vec<String>,
        px: u32,
        cx: &mut Context<V>,
        field: fn(&mut V) -> &mut Icons,
    ) {
        let wanted: Vec<Key> = ids
            .into_iter()
            .map(|id| (id, px))
            .filter(|key| !self.loaded.contains_key(key) && self.asked.insert(key.clone()))
            .collect();
        if wanted.is_empty() {
            return;
        }
        let (send, received) = async_channel::unbounded();
        let failed = {
            let mut queue = queue().lock().unwrap_or_else(|err| err.into_inner());
            if queue.running {
                queue.batches.push_back((wanted.clone(), send));
                None
            } else {
                match std::thread::Builder::new()
                    .name("breve-launcher-icons".into())
                    .spawn(worker)
                {
                    Ok(_) => {
                        queue.running = true;
                        queue.batches.push_back((wanted.clone(), send));
                        None
                    }
                    Err(err) => Some(err),
                }
            }
        };
        if let Some(err) = failed {
            for key in wanted {
                self.asked.remove(&key);
            }
            eprintln!("breve: could not start the launcher's icon loader: {err}");
            return;
        }
        cx.spawn(async move |this, cx| {
            while let Ok(batch) = received.recv().await {
                let updated = this.update(cx, |this, cx| {
                    let icons = field(this);
                    let had = icons.loaded.len();
                    for (key, image) in batch {
                        if let Some(image) = image {
                            icons.loaded.insert(key, image);
                        }
                    }
                    if icons.loaded.len() != had {
                        cx.notify();
                    }
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }
}

fn worker() {
    win32::with_com(COINIT_MULTITHREADED, || {
        while let Some((keys, send)) = take_batch() {
            let mut batch = Vec::new();
            for key in keys {
                let image = load(&key);
                batch.push((key, image));
                if batch.len() == 8 && send.send_blocking(std::mem::take(&mut batch)).is_err() {
                    break;
                }
            }
            if !batch.is_empty() {
                send.send_blocking(batch).log_err();
            }
        }
    })
}

fn take_batch() -> Option<Batch> {
    let mut queue = queue().lock().unwrap_or_else(|err| err.into_inner());
    match queue.batches.pop_front() {
        Some(batch) => Some(batch),
        None => {
            queue.running = false;
            None
        }
    }
}

fn load(key: &Key) -> Option<Arc<RenderImage>> {
    let (id, px) = key;
    let cache = cache_file(id, *px);
    if let Some(file) = &cache
        && let Ok(png) = std::fs::read(file)
        && let Some(image) = render_png(&png)
    {
        return Some(image);
    }
    let size = i32::try_from(*px).ok().filter(|size| *size > 0)?;
    let image = icon::load_parsing_name(id, size)
        .or_else(|| icon::load_parsing_name(&format!("shell:AppsFolder\\{id}"), size))?;
    if let Some(file) = &cache {
        keep(file, &image);
    }
    Some(image)
}

fn keep(file: &Path, image: &Arc<RenderImage>) {
    let saved = png(image)
        .ok_or_else(|| std::io::Error::other("the icon has no pixels"))
        .and_then(|png| {
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let tmp = file.with_extension("tmp");
            std::fs::write(&tmp, png).and_then(|()| std::fs::rename(&tmp, file))
        });
    if let Err(err) = saved {
        eprintln!("breve: could not keep a launcher icon: {err}");
    }
}

/// The PNG bytes of a GPUI image, whose pixels are BGRA while PNG's are RGBA.
fn png(image: &RenderImage) -> Option<Vec<u8>> {
    let size = image.size(0);
    let width = u32::try_from(size.width.0).ok()?;
    let height = u32::try_from(size.height.0).ok()?;
    let mut pixels = image.as_bytes(0)?.to_vec();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let rgba = RgbaImage::from_raw(width, height, pixels)?;
    let mut png = Vec::new();
    rgba.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .ok()?;
    Some(png)
}

/// A cached PNG as GPUI pixels (see [`png`]).
fn render_png(png: &[u8]) -> Option<Arc<RenderImage>> {
    let mut rgba = image::load_from_memory(png).ok()?.into_rgba8();
    for pixel in rgba.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![Frame::new(rgba)])))
}

fn cache_file(id: &str, px: u32) -> Option<PathBuf> {
    super::cache::folder().map(|folder| {
        folder
            .join("icons")
            .join(format!("{:016x}-{px}.png", fnv1a(id)))
    })
}

/// FNV-1a, stable across Rust versions unlike `DefaultHasher`.
fn fnv1a(text: &str) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv1a_is_stable() {
        assert_eq!(fnv1a(""), 0xcbf29ce484222325);
        assert_eq!(fnv1a("a"), 0xaf63dc4c8601ec8c);
        assert_eq!(fnv1a("breve"), fnv1a("breve"));
        assert_ne!(fnv1a("breve"), fnv1a("Breve"));
    }

    #[test]
    fn png_pixels_round_trip_in_gpui_order() {
        let bgra = vec![30, 20, 10, 255, 60, 50, 40, 128];
        let image = Arc::new(RenderImage::new(vec![Frame::new(
            RgbaImage::from_raw(2, 1, bgra.clone()).unwrap(),
        )]));
        let png = png(&image).unwrap();
        let back = render_png(&png).unwrap();
        assert_eq!(back.as_bytes(0), Some(bgra.as_slice()));
    }
}
