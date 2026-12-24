//! Quick convert's menu: what a selection is offered first and, once Convert is opened, the formats,
//! less the one the files already are; and where each choice sits. Files of one kind always get the
//! same choices in the same order, so each is at the same place every time.

use std::path::{Path, PathBuf};

use crate::glide::Place;
use crate::image_ops::Format;
use crate::pdf::PageFormat;
use crate::transform::Kind;
use crate::video::{AudioFormat, VideoFormat};

/// Something the menu offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Opens the formats files of this kind convert to.
    Convert(Kind),
    /// Runs as soon as it's picked.
    Pick(Pick),
}

/// What picking a choice does.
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

/// What a click on a choice did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// Nothing is there.
    Miss,
    /// The formats took the first choices' place.
    Opened,
    /// This is what to run.
    Picked(Pick),
}

/// The menu on screen: the first choices, or the formats once Convert is opened.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Menu {
    choices: Vec<Choice>,
    /// The extension every file shares, if they do.
    own: Option<String>,
}

impl Menu {
    pub fn new(files: &[PathBuf]) -> Menu {
        Menu {
            choices: first_choices(files),
            own: shared_extension(files),
        }
    }

    /// Whether it shows the formats.
    fn is_formats(&self) -> bool {
        (self.choices.iter()).any(|choice| match choice {
            Choice::Pick(Pick::Convert { .. }) => true,
            Choice::Convert(_) | Choice::Pick(Pick::Zip | Pick::Extract | Pick::More) => false,
        })
    }

    pub fn layout(&self) -> Layout {
        let count = self.choices.len();
        if self.is_formats() {
            Layout::under(count)
        } else {
            Layout::beside(count)
        }
    }

    pub fn choices(&self) -> &[Choice] {
        &self.choices
    }

    pub fn click(&mut self, at: usize) -> Click {
        match self.choices.get(at).copied() {
            None => Click::Miss,
            Some(Choice::Convert(kind)) => {
                self.choices = format_choices(kind, self.own.as_deref());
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

/// The first choices for `files` (files, not folders): Extract when they're all zips, Convert when
/// they're all one kind Convert takes, then Zip, which a lone zip doesn't get, and More last.
/// Empty for no files.
pub fn first_choices(files: &[PathBuf]) -> Vec<Choice> {
    let Some(first) = files.first() else {
        return Vec::new();
    };
    let zips = files.iter().all(|file| is_zip(file));
    let kind = Kind::of(first);
    let mut choices = Vec::new();
    if zips {
        choices.push(Choice::Pick(Pick::Extract));
    }
    if formats(kind) > 0 && files.iter().all(|file| Kind::of(file) == kind) {
        choices.push(Choice::Convert(kind));
    }
    if !(zips && files.len() == 1) {
        choices.push(Choice::Pick(Pick::Zip));
    }
    choices.push(Choice::Pick(Pick::More));
    choices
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

/// Every format files of `kind` convert to, in the panel's order, but the one
/// they all are already, `own`. A format sharing its extension with another (MP4 in H.264 or
/// HEVC) stays, since converting to it changes the codec.
pub fn format_choices(kind: Kind, own: Option<&str>) -> Vec<Choice> {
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

/// Round everything in the menu, and the bar's height: the files, and the first choices beside them.
const PAD: f32 = 8.0;
pub const BAR: f32 = 64.0;
/// What the files' picture and name take at the bar's left.
pub const FILES: f32 = 184.0;
/// A choice beside the files, a format's height, and a format's least width.
const CHOICE: f32 = 74.0;
const FORMAT: (f32, f32) = (78.0, 44.0);
/// The formats' own width, so the menu keeps it whatever they are.
const FORMATS: f32 = 390.0;
/// The button back to the first choices, a circle at the bar's right.
const BACK: f32 = 34.0;

/// Where everything in the menu is, in logical pixels from its top left corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub size: (f32, f32),
    /// Each choice's place, in their order.
    pub cells: Vec<Place>,
    /// How many are in a row.
    pub columns: usize,
    /// The button that goes back, on the formats.
    pub back: Option<Place>,
}

/// Which way the keys go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Next,
    Previous,
    Up,
    Down,
}

impl Layout {
    /// The first choices, in a bar beside the files.
    fn beside(count: usize) -> Self {
        let cell = |at: usize| Place {
            left: FILES + CHOICE * at as f32,
            top: PAD,
            width: CHOICE,
            height: BAR - 2.0 * PAD,
        };
        Self {
            size: (FILES + CHOICE * count as f32 + PAD, BAR),
            cells: (0..count).map(cell).collect(),
            columns: count.max(1),
            back: None,
        }
    }

    /// The formats, in even rows under the files.
    fn under(count: usize) -> Self {
        let most = ((FORMATS - 2.0 * PAD) / FORMAT.0) as usize;
        // As few rows as they go in, and then as full as those can be.
        let columns = count.div_ceil(count.div_ceil(most).max(1)).max(1);
        let width = (FORMATS - 2.0 * PAD) / columns as f32;
        let cell = |at: usize| Place {
            left: PAD + width * (at % columns) as f32,
            top: BAR + FORMAT.1 * (at / columns) as f32,
            width,
            height: FORMAT.1,
        };
        let inset = (BAR - BACK) / 2.0;
        Self {
            size: (
                FORMATS,
                BAR + FORMAT.1 * count.div_ceil(columns) as f32 + PAD,
            ),
            cells: (0..count).map(cell).collect(),
            columns,
            back: Some(Place {
                left: FORMATS - inset - BACK,
                top: inset,
                width: BACK,
                height: BACK,
            }),
        }
    }

    /// The choice at `x`, `y`.
    pub fn hit(&self, (x, y): (f32, f32)) -> Option<usize> {
        self.cells.iter().position(|cell| holds(cell, (x, y)))
    }

    pub fn is_back(&self, at: (f32, f32)) -> bool {
        self.back.is_some_and(|back| holds(&back, at))
    }

    /// The choice the keys go to from `from`. Sideways they run on round every choice; up and down
    /// they stay in the column, and where that ends.
    pub fn moved(&self, from: Option<usize>, way: Way) -> Option<usize> {
        let count = self.cells.len();
        let last = count.checked_sub(1)?;
        let Some(from) = from else {
            return Some(match way {
                Way::Next | Way::Down => 0,
                Way::Previous | Way::Up => last,
            });
        };
        Some(match way {
            Way::Next => (from + 1) % count,
            Way::Previous => (from + last) % count,
            Way::Up => from.checked_sub(self.columns).unwrap_or(from),
            Way::Down if from + self.columns <= last => from + self.columns,
            // Under it there may be only a shorter row.
            Way::Down if from / self.columns < last / self.columns => last,
            Way::Down => from,
        })
    }
}

fn holds(place: &Place, (x, y): (f32, f32)) -> bool {
    (place.left..place.left + place.width).contains(&x)
        && (place.top..place.top + place.height).contains(&y)
}

/// Seconds a menu's choices take to come in, all of them.
pub const REVEAL: f32 = 0.3;
/// Seconds one takes, once its turn comes.
const ONE_IN: f32 = 0.2;

/// How far choice `index` of `count` has come in, 0 to 1, `elapsed` seconds after they
/// appeared: in their order, each a beat after the one before, eased out.
pub fn reveal(elapsed: f32, index: usize, count: usize) -> f32 {
    let beat = match count {
        0 | 1 => 0.0,
        _ => ((REVEAL - ONE_IN) / (count - 1) as f32).min(0.03),
    };
    let t = ((elapsed - index as f32 * beat) / ONE_IN).clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_come_in_one_after_another_and_all_on_time() {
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
    fn the_first_choices_follows_the_files() {
        use Choice::Pick as P;
        let (zip, extract, more) = (P(Pick::Zip), P(Pick::Extract), P(Pick::More));
        let convert = |kind| Choice::Convert(kind);
        assert_eq!(
            first_choices(&files(&["photo.png"])),
            [convert(Kind::Image), zip, more]
        );
        assert_eq!(
            first_choices(&files(&["a.MOV", "b.mp4"])),
            [convert(Kind::Video), zip, more]
        );
        assert_eq!(
            first_choices(&files(&["song.flac"])),
            [convert(Kind::Audio), zip, more]
        );
        assert_eq!(
            first_choices(&files(&["doc.pdf"])),
            [convert(Kind::Pdf), zip, more]
        );
        assert_eq!(
            first_choices(&files(&["bundle.zip"])),
            [extract, more],
            "a lone zip only extracts"
        );
        assert_eq!(
            first_choices(&files(&["a.zip", "b.ZIP"])),
            [extract, zip, more]
        );
        assert_eq!(
            first_choices(&files(&["a.png", "b.mp3"])),
            [zip, more],
            "converting needs one kind"
        );
        assert_eq!(first_choices(&files(&["notes.txt"])), [zip, more]);
        assert!(first_choices(&[]).is_empty());
        assert!(Menu::new(&[]).choices().is_empty());
    }

    #[test]
    fn a_kind_gets_the_same_choices_however_many_files() {
        assert_eq!(
            first_choices(&files(&["a.png"])),
            first_choices(&files(&["a.jpg", "b.webp", "c.heic"]))
        );
    }

    #[test]
    fn convert_opens_the_formats_and_a_format_is_picked() {
        let mut menu = Menu::new(&files(&["clip.mp4"]));
        assert_eq!(menu.click(0), Click::Opened);
        assert_eq!(
            menu.choices().len(),
            9,
            "five video formats, four for the sound alone"
        );
        assert_eq!(
            menu.click(1),
            Click::Picked(Pick::Convert {
                kind: Kind::Video,
                format: 1
            })
        );
        assert_eq!(menu.click(9), Click::Miss);
    }

    #[test]
    fn the_formats_leave_out_the_one_the_files_already_are() {
        let second = |names: &[&str]| {
            let mut menu = Menu::new(&files(names));
            assert_eq!(menu.click(0), Click::Opened);
            (menu.choices().iter())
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
    fn a_pick_on_the_first_choices_runs_at_once() {
        let mut menu = Menu::new(&files(&["a.png", "b.mp3"]));
        assert_eq!(menu.click(0), Click::Picked(Pick::Zip));
        assert_eq!(menu.click(1), Click::Picked(Pick::More));
        assert_eq!(menu.click(2), Click::Miss);
        assert_eq!(menu.choices().len(), 2, "a miss changes nothing");
    }

    #[test]
    fn every_choice_is_hit_where_it_is_and_lies_inside() {
        for count in 1..=10 {
            for layout in [Layout::beside(count), Layout::under(count)] {
                assert_eq!(layout.cells.len(), count);
                for (at, cell) in layout.cells.iter().enumerate() {
                    let middle = (cell.left + cell.width / 2.0, cell.top + cell.height / 2.0);
                    assert_eq!(layout.hit(middle), Some(at));
                    assert!(cell.left + cell.width <= layout.size.0 - PAD + 0.01);
                    assert!(cell.top + cell.height <= layout.size.1 - PAD + 0.01);
                }
                assert_eq!(layout.hit((10.0, 10.0)), None, "the files pick nothing");
            }
        }
    }

    #[test]
    fn formats_fill_even_rows() {
        let columns = [(2, 2), (4, 4), (5, 3), (8, 4), (9, 3), (10, 4)];
        for (count, expected) in columns {
            assert_eq!(Layout::under(count).columns, expected, "{count}");
        }
    }

    #[test]
    fn the_keys_reach_every_choice() {
        let layout = Layout::under(9);
        assert_eq!(layout.moved(None, Way::Next), Some(0));
        assert_eq!(layout.moved(Some(8), Way::Next), Some(0));
        assert_eq!(layout.moved(Some(0), Way::Previous), Some(8));
        assert_eq!(layout.moved(Some(1), Way::Down), Some(4));
        assert_eq!(layout.moved(Some(1), Way::Up), Some(1));
        let short = Layout::under(5);
        assert_eq!(short.moved(Some(2), Way::Down), Some(4), "a shorter row");
        assert_eq!(short.moved(Some(4), Way::Down), Some(4));
    }
}
