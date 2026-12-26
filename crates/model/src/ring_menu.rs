//! Quick convert's ring, after Zest's: what a selection is offered on the first ring and the
//! second, which leaves out the format the files already are, and which sector a point is over. Files of one kind always get the same choices in
//! the same order, so each sits at the same angle every time and a flick toward it becomes habit.

use std::f32::consts::TAU;
use std::path::{Path, PathBuf};

use crate::image_ops::Format;
use crate::pdf::PageFormat;
use crate::transform::Kind;
use crate::video::{AudioFormat, VideoFormat};

/// A sector on either ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Opens the second ring: the formats files of this kind convert to.
    Convert(Kind),
    /// Runs as soon as it's picked.
    Pick(Pick),
}

/// What picking a sector does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// Transform's Convert, `format` being the place in the panel's list for `kind`, which is
    /// what the panel's `Options::convert` holds.
    Convert { kind: Kind, format: usize },
    /// Transform's Zip.
    Zip,
    /// Each zip extracts to a folder beside it.
    Extract,
    /// The Transform panel opens with the files, for anything that needs options.
    More,
}

/// What a click on a sector did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// Nothing is there.
    Miss,
    /// The second ring took the first's place.
    Opened,
    /// This is what to run.
    Picked(Pick),
}

/// The ring on screen: the first, or the second once Convert is opened.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ring {
    choices: Vec<Choice>,
    /// The extension every file shares, if they do.
    own: Option<String>,
}

impl Ring {
    pub fn new(files: &[PathBuf]) -> Ring {
        Ring {
            choices: first_ring(files),
            own: shared_extension(files),
        }
    }

    /// The sectors, clockwise from the top.
    pub fn choices(&self) -> &[Choice] {
        &self.choices
    }

    /// The extension every file shares, if they do.
    pub fn own(&self) -> Option<&str> {
        self.own.as_deref()
    }

    pub fn click(&mut self, sector: usize) -> Click {
        match self.choices.get(sector).copied() {
            None => Click::Miss,
            Some(Choice::Convert(kind)) => {
                self.choices = second_ring(kind, self.own.as_deref());
                Click::Opened
            }
            Some(Choice::Pick(pick)) => Click::Picked(pick),
        }
    }
}

/// How many formats Convert offers files of `kind`, as the panel lists them: the video formats
/// then a video's sound alone, for a video.
pub fn formats(kind: Kind) -> usize {
    match kind {
        Kind::Image => Format::ALL.len(),
        Kind::Video => VideoFormat::ALL.len() + AudioFormat::FROM_VIDEO.len(),
        Kind::Audio => AudioFormat::ALL.len(),
        Kind::Pdf => PageFormat::ALL.len(),
        Kind::Other => 0,
    }
}

fn is_zip(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
}

/// The first ring for `files` (files, not folders): Extract when they're all zips, Convert when
/// they're all one kind Convert takes, then Zip, which a lone zip doesn't get, and More last.
/// Empty for no files.
pub fn first_ring(files: &[PathBuf]) -> Vec<Choice> {
    let Some(first) = files.first() else {
        return Vec::new();
    };
    let zips = files.iter().all(|file| is_zip(file));
    let kind = Kind::of(first);
    let mut ring = Vec::new();
    if zips {
        ring.push(Choice::Pick(Pick::Extract));
    }
    if formats(kind) > 0 && files.iter().all(|file| Kind::of(file) == kind) {
        ring.push(Choice::Convert(kind));
    }
    if !(zips && files.len() == 1) {
        ring.push(Choice::Pick(Pick::Zip));
    }
    ring.push(Choice::Pick(Pick::More));
    ring
}

/// The extension of format `format` in the panel's list for `kind`.
fn extension(kind: Kind, format: usize) -> Option<&'static str> {
    match kind {
        Kind::Image => Format::ALL.get(format).map(|format| format.extension()),
        Kind::Video => (VideoFormat::ALL.iter().map(|format| format.extension()))
            .chain(
                AudioFormat::FROM_VIDEO
                    .iter()
                    .map(|format| format.extension()),
            )
            .nth(format),
        Kind::Audio => AudioFormat::ALL
            .get(format)
            .map(|format| format.extension()),
        Kind::Pdf => PageFormat::ALL.get(format).map(|format| format.extension()),
        Kind::Other => None,
    }
}

/// The extension all `files` have, spelled as the formats spell it, when they share one.
fn shared_extension(files: &[PathBuf]) -> Option<String> {
    let mut extensions = files.iter().map(|file| {
        let ext = (file.extension()?.to_str()?).to_ascii_lowercase();
        Some(match ext.as_str() {
            "jpeg" | "jfif" => "jpg".into(),
            "tif" => "tiff".into(),
            "heif" => "heic".into(),
            _ => ext,
        })
    });
    let first = extensions.next()??;
    extensions
        .all(|ext| ext.as_deref() == Some(&first))
        .then_some(first)
}

/// The second ring: every format files of `kind` convert to, in the panel's order, but the one
/// they all are already, `own`. A format sharing its extension with another (MP4 in H.264 or
/// HEVC) stays, since converting to it changes the codec.
pub fn second_ring(kind: Kind, own: Option<&str>) -> Vec<Choice> {
    let count = formats(kind);
    let is_own = |format: usize| {
        let ext = extension(kind, format);
        own.is_some()
            && ext == own
            && (0..count).filter(|f| extension(kind, *f) == ext).count() == 1
    };
    (0..count)
        .filter(|format| !is_own(*format))
        .map(|format| Choice::Pick(Pick::Convert { kind, format }))
        .collect()
}

/// The angle of the middle of sector `index` of `count`, in radians clockwise from the top.
pub fn middle(index: usize, count: usize) -> f32 {
    index as f32 / count as f32 * TAU
}

/// The sector of `count`, laid evenly round the ring from the top, that a point `offset` from
/// the ring's centre (x right, y down) is over. `None` in the hole inside `inner` and past
/// `outer`, so a press in the middle picks nothing.
pub fn sector_at(offset: (f32, f32), count: usize, (inner, outer): (f32, f32)) -> Option<usize> {
    let (x, y) = offset;
    if count == 0 || !(inner..=outer).contains(&x.hypot(y)) {
        return None;
    }
    let clockwise = x.atan2(-y).rem_euclid(TAU);
    let width = TAU / count as f32;
    Some(((clockwise + width / 2.0) / width) as usize % count)
}

/// Seconds a ring's sectors take to come in, all of them.
pub const REVEAL: f32 = 0.3;
/// Seconds one sector takes, once its turn comes.
const SECTOR_IN: f32 = 0.2;

/// How far sector `index` of `count` has come in, 0 to 1, `elapsed` seconds after its ring
/// appeared: clockwise from the top, each a beat after the one before, eased out.
pub fn reveal(elapsed: f32, index: usize, count: usize) -> f32 {
    let beat = match count {
        0 | 1 => 0.0,
        _ => ((REVEAL - SECTOR_IN) / (count - 1) as f32).min(0.03),
    };
    let t = ((elapsed - index as f32 * beat) / SECTOR_IN).clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAND: (f32, f32) = (52.0, 112.0);

    #[test]
    fn sectors_come_in_clockwise_and_all_are_in_on_time() {
        for count in 1..=12 {
            assert_eq!(reveal(0.0, 0, count), 0.0);
            for index in 0..count {
                assert_eq!(reveal(REVEAL, index, count), 1.0, "{index} of {count}");
            }
        }
        let early = 0.05;
        assert!(reveal(early, 0, 10) > reveal(early, 1, 10));
        assert!(reveal(early, 1, 10) > reveal(early, 9, 10));
        let mut last = 0.0;
        for step in 0..=30 {
            let now = reveal(step as f32 / 100.0, 3, 6);
            assert!(now >= last, "never goes back");
            last = now;
        }
    }

    fn files(names: &[&str]) -> Vec<PathBuf> {
        names
            .iter()
            .map(|name| PathBuf::from(r"C:\in").join(name))
            .collect()
    }

    #[test]
    fn the_first_ring_follows_the_files() {
        use Choice::Pick as P;
        let (zip, extract, more) = (P(Pick::Zip), P(Pick::Extract), P(Pick::More));
        let convert = |kind| Choice::Convert(kind);
        assert_eq!(
            first_ring(&files(&["photo.png"])),
            [convert(Kind::Image), zip, more]
        );
        assert_eq!(
            first_ring(&files(&["a.MOV", "b.mp4"])),
            [convert(Kind::Video), zip, more]
        );
        assert_eq!(
            first_ring(&files(&["song.flac"])),
            [convert(Kind::Audio), zip, more]
        );
        assert_eq!(
            first_ring(&files(&["doc.pdf"])),
            [convert(Kind::Pdf), zip, more]
        );
        assert_eq!(
            first_ring(&files(&["bundle.zip"])),
            [extract, more],
            "a lone zip only extracts"
        );
        assert_eq!(
            first_ring(&files(&["a.zip", "b.ZIP"])),
            [extract, zip, more]
        );
        assert_eq!(
            first_ring(&files(&["a.png", "b.mp3"])),
            [zip, more],
            "converting needs one kind"
        );
        assert_eq!(first_ring(&files(&["notes.txt"])), [zip, more]);
        assert!(first_ring(&[]).is_empty());
        assert!(Ring::new(&[]).choices().is_empty());
    }

    #[test]
    fn a_kind_gets_the_same_ring_however_many_files() {
        assert_eq!(
            first_ring(&files(&["a.png"])),
            first_ring(&files(&["a.jpg", "b.webp", "c.heic"]))
        );
    }

    #[test]
    fn convert_opens_the_formats_and_a_format_is_picked() {
        let mut ring = Ring::new(&files(&["clip.mp4"]));
        assert_eq!(ring.click(0), Click::Opened);
        assert_eq!(
            ring.choices().len(),
            9,
            "five video formats, four for the sound alone"
        );
        assert_eq!(
            ring.click(1),
            Click::Picked(Pick::Convert {
                kind: Kind::Video,
                format: 1
            })
        );
        assert_eq!(ring.click(9), Click::Miss);
    }

    #[test]
    fn the_formats_leave_out_the_one_the_files_already_are() {
        let second = |names: &[&str]| {
            let mut ring = Ring::new(&files(names));
            assert_eq!(ring.click(0), Click::Opened);
            (ring.choices().iter())
                .filter_map(|choice| match choice {
                    Choice::Pick(Pick::Convert { format, .. }) => Some(*format),
                    Choice::Convert(_) | Choice::Pick(_) => None,
                })
                .collect::<Vec<_>>()
        };
        let png = Format::ALL.iter().position(|f| *f == Format::Png);
        let jpeg = Format::ALL.iter().position(|f| *f == Format::Jpeg);
        assert!(!second(&["a.png"]).contains(&png.unwrap_or(99)));
        assert_eq!(second(&["a.png", "b.PNG"]).len(), Format::ALL.len() - 1);
        assert!(!second(&["a.JPEG", "b.jfif"]).contains(&jpeg.unwrap_or(99)));
        assert_eq!(
            second(&["a.png", "b.jpg"]).len(),
            Format::ALL.len(),
            "two formats, none hidden"
        );
        assert_eq!(second(&["clip.mov"]).len(), 8, "MOV hidden");
        assert_eq!(
            second(&["clip.mp4"]).len(),
            9,
            "an MP4 can still change codec"
        );
        assert_eq!(second(&["song.flac"]).len(), 5);
        assert_eq!(second(&["doc.pdf"]).len(), 2);
    }

    #[test]
    fn a_pick_on_the_first_ring_runs_at_once() {
        let mut ring = Ring::new(&files(&["a.png", "b.mp3"]));
        assert_eq!(ring.click(0), Click::Picked(Pick::Zip));
        assert_eq!(ring.click(1), Click::Picked(Pick::More));
        assert_eq!(ring.click(2), Click::Miss);
        assert_eq!(ring.choices().len(), 2, "a miss changes nothing");
    }

    #[test]
    fn the_first_sector_is_at_the_top_and_the_rest_go_clockwise() {
        assert_eq!(sector_at((0.0, -80.0), 4, BAND), Some(0));
        assert_eq!(sector_at((80.0, 0.0), 4, BAND), Some(1));
        assert_eq!(sector_at((0.0, 80.0), 4, BAND), Some(2));
        assert_eq!(sector_at((-80.0, 0.0), 4, BAND), Some(3));
        assert_eq!(
            sector_at((-10.0, -80.0), 4, BAND),
            Some(0),
            "left of the top"
        );
    }

    #[test]
    fn the_hole_and_beyond_the_ring_pick_nothing() {
        assert_eq!(sector_at((0.0, 0.0), 3, BAND), None);
        assert_eq!(sector_at((0.0, -40.0), 3, BAND), None);
        assert_eq!(sector_at((0.0, -120.0), 3, BAND), None);
        assert_eq!(sector_at((0.0, -80.0), 0, BAND), None);
    }

    #[test]
    fn every_point_on_the_band_is_over_the_sector_drawn_there() {
        for count in 1..=10 {
            for index in 0..count {
                let angle = middle(index, count);
                let point = (80.0 * angle.sin(), -80.0 * angle.cos());
                assert_eq!(
                    sector_at(point, count, BAND),
                    Some(index),
                    "{index} of {count}"
                );
            }
            let hits = (0..360)
                .filter_map(|degree| {
                    let angle = (degree as f32).to_radians();
                    sector_at((80.0 * angle.sin(), -80.0 * angle.cos()), count, BAND)
                })
                .count();
            assert_eq!(hits, 360, "no gaps with {count} sectors");
        }
    }
}
