//! Opening what the launcher lists. The launcher lists nothing on Linux yet; a file it is given
//! opens with its default handler.

use crate::os;
use model::launcher::Entry;

pub(crate) fn open(entry: &Entry) {
    open_location_or_file(entry, false);
}

/// No elevation from the launcher on Linux: it opens as [`open`] does.
pub(crate) fn open_as_admin(entry: &Entry) {
    open_location_or_file(entry, false);
}

pub(crate) fn open_location(entry: &Entry) {
    open_location_or_file(entry, true);
}

fn open_location_or_file(entry: &Entry, location: bool) {
    let Some(path) = entry.path.clone() else {
        return;
    };
    let spawned = std::thread::Builder::new()
        .name("breve-launch".into())
        .spawn(move || {
            let opened = if location {
                os::show_in_folder(&path)
            } else {
                os::open_path(&path)
            };
            if !opened {
                eprintln!("breve: could not open {}", path.display());
            }
        });
    if let Err(err) = spawned {
        eprintln!("breve: could not start opening a launcher entry: {err}");
    }
}
