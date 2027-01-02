//! What each action asks before it runs, as a list of rows any view can draw: a label, and the controls after it.

use std::path::{Path, PathBuf};

use model::transform::{Action, Kind, name_problem, rename_targets};
use model::video::GIF_MAX;

/// Something picked from a short list of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    By,
    Target,
    PdfQuality,
    ImageFormat,
    LargestSide,
    Resolution,
    Bitrate,
    ConvertTo,
    PageDots,
    ResizeBy,
    ResizeSide,
    Percent,
    Fit,
    Turn,
    PageSize,
    Exactness,
    FramesPerSecond,
    GifWidth,
}

const CHOICES: usize = Choice::GifWidth as usize + 1;

/// Something typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    ZipName,
    Rename,
    Width,
    Height,
}

const FIELDS: usize = Field::Height as usize + 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// Every choice side by side.
    Segments(Choice),
    /// The one chosen, and the rest in a list that opens.
    Menu(Choice),
    Quality,
    Field(Field),
    /// Plain words between two controls.
    Words(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Option(&'static str, Vec<Control>),
    /// The clip, and the part of it that is kept.
    Range,
    /// A line of help, and how many lines it is.
    Note(String, u8),
}

/// What is chosen for every action, kept while the panel is open so that going back to one finds it as it was.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    chosen: [usize; CHOICES],
    typed: [String; FIELDS],
    /// 0.1 to 1.
    pub quality: f32,
    /// The part of a clip to keep, as shares of its length.
    pub range: (f32, f32),
}

/// The range never closes past this share of the clip.
const NARROWEST: f32 = 0.01;

impl Default for Options {
    fn default() -> Self {
        let mut options = Self {
            chosen: [0; CHOICES],
            typed: Default::default(),
            quality: 0.75,
            range: (0.0, 1.0),
        };
        let first = [
            (Choice::PdfQuality, 1),
            (Choice::LargestSide, 3),
            (Choice::Target, 3),
            (Choice::Bitrate, 3),
            (Choice::PageDots, 1),
            (Choice::ResizeSide, 4),
            (Choice::Percent, 2),
            (Choice::Turn, 1),
            (Choice::FramesPerSecond, 1),
            (Choice::GifWidth, 1),
        ];
        for (choice, at) in first {
            options.choose(choice, at);
        }
        options.type_in(Field::ZipName, "Archive".into());
        options
    }
}

const SIDES: [&str; 8] = [
    "Original", "3840 px", "2560 px", "1920 px", "1600 px", "1280 px", "1024 px", "640 px",
];

/// What `choice` offers for files of `kind`.
pub fn labels(choice: Choice, kind: Kind) -> &'static [&'static str] {
    let media = matches!(kind, Kind::Video | Kind::Audio);
    match choice {
        Choice::By => &["Quality", "File size"],
        Choice::Target if media => &[
            "8 MB", "10 MB", "25 MB", "50 MB", "100 MB", "250 MB", "500 MB",
        ],
        Choice::Target if kind == Kind::Pdf => &["500 KB", "1 MB", "2 MB", "5 MB", "10 MB"],
        Choice::Target => &["100 KB", "250 KB", "500 KB", "1 MB", "2 MB", "5 MB"],
        Choice::PdfQuality => &["High", "Balanced", "Smallest"],
        Choice::ImageFormat => &[
            "Most compatible",
            "Same as original",
            "JPEG",
            "PNG",
            "HEIC",
            "WebP",
            "AVIF",
        ],
        Choice::LargestSide => &SIDES,
        // Left as it is, it would not be resized.
        Choice::ResizeSide => SIDES.split_at(1).1,
        Choice::Resolution => &["Original", "4K", "1440p", "1080p", "720p", "480p"],
        Choice::Bitrate => &["320 kbps", "256 kbps", "192 kbps", "128 kbps", "96 kbps"],
        Choice::ConvertTo => match kind {
            Kind::Video => &[
                "MP4 (H.264)",
                "MP4 (HEVC)",
                "MOV",
                "WebM",
                "MKV",
                "M4A (audio only)",
                "MP3 (audio only)",
                "WAV (audio only)",
                "FLAC (audio only)",
            ],
            Kind::Audio => &["M4A (AAC)", "MP3", "WAV", "FLAC", "OGG (Opus)", "AIFF"],
            Kind::Pdf => &["PNG images", "JPEG images"],
            Kind::Image | Kind::Other => &[
                "JPEG", "PNG", "HEIC", "WebP", "AVIF", "TIFF", "GIF", "BMP", "ICO", "PDF",
            ],
        },
        Choice::PageDots => &["72 dpi", "150 dpi", "300 dpi"],
        Choice::ResizeBy => &["Largest side", "Percent", "Exact"],
        Choice::Percent => &["200%", "75%", "50%", "33%", "25%", "10%"],
        Choice::Fit => &["Fit", "Fill"],
        // A page turns but has no mirror image.
        Choice::Turn if kind == Kind::Pdf => &["Left", "Right", "180°"],
        Choice::Turn => &["Left", "Right", "180°", "Flip ↔", "Flip ↕"],
        Choice::PageSize => &["Fit to image", "A4", "Letter"],
        Choice::Exactness => &["Exact", "Fast"],
        Choice::FramesPerSecond => &["10 fps", "15 fps", "24 fps"],
        Choice::GifWidth => &["320 px", "480 px", "640 px", "Original"],
    }
}

impl Options {
    /// Which of its labels `choice` is on, for files of `kind`.
    pub fn chosen(&self, choice: Choice, kind: Kind) -> usize {
        self.chosen[choice as usize].min(labels(choice, kind).len() - 1)
    }

    pub fn typed(&self, field: Field) -> &str {
        &self.typed[field as usize]
    }

    pub(crate) fn choose(&mut self, choice: Choice, at: usize) {
        self.chosen[choice as usize] = at;
    }

    /// A side takes digits only.
    pub(crate) fn type_in(&mut self, field: Field, typed: String) {
        self.typed[field as usize] = match field {
            Field::ZipName | Field::Rename => typed,
            Field::Width | Field::Height => {
                typed.chars().filter(char::is_ascii_digit).take(5).collect()
            }
        };
    }

    /// Move one end of the range, which stops short of the other.
    pub(crate) fn range_to(&mut self, end: End, at: f32) {
        let (from, to) = self.range;
        self.range = match end {
            End::Start => (at.clamp(0.0, to - NARROWEST), to),
            End::Finish => (from, at.clamp(from + NARROWEST, 1.0)),
        };
    }

    /// The range, cut back from its end where a GIF of it would be too long.
    pub(crate) fn gif_range(&self, length: f32) -> (f32, f32) {
        let (from, to) = self.range;
        (
            from,
            to.min(from + GIF_MAX.as_secs_f32() / length.max(0.001)),
        )
    }

    /// Start from what suits these files: a new name from the first's, and a size a video can reach.
    pub(crate) fn suit(&mut self, files: &[(PathBuf, Kind)]) {
        let stem = files.first().and_then(|(path, _)| path.file_stem());
        if self.typed(Field::Rename).is_empty()
            && let Some(stem) = stem
        {
            self.type_in(Field::Rename, stem.to_string_lossy().into_owned());
        }
        if files.iter().any(|(_, kind)| *kind == Kind::Video)
            && self.chosen[Choice::Target as usize] == 3
        {
            self.choose(Choice::Target, 2);
        }
    }

    /// Whether `action` can run as things are. A part of a clip needs the clip's `length`.
    pub fn ready(&self, action: Action, kind: Kind, length: Option<f32>) -> bool {
        let side = |field| self.typed(field).parse::<u32>().is_ok_and(|side| side > 0);
        match action {
            Action::Rename => name_problem(self.typed(Field::Rename)).is_none(),
            Action::Zip => name_problem(self.typed(Field::ZipName)).is_none(),
            Action::Trim => length.is_some(),
            Action::MakeGif => {
                // A range cut to fit is a rounding away from it.
                let most = GIF_MAX.as_secs_f32() + 0.01;
                length.is_some_and(|length| self.seconds(length) <= most)
            }
            Action::Resize if self.chosen(Choice::ResizeBy, kind) == 2 => {
                side(Field::Width) && side(Field::Height)
            }
            Action::Compress
            | Action::Convert
            | Action::Resize
            | Action::RemoveBackground
            | Action::Rotate
            | Action::RemoveMetadata
            | Action::CombinePdf => true,
        }
    }

    /// How long the range is, of a clip `length` seconds long.
    pub fn seconds(&self, length: f32) -> f32 {
        (self.range.1 - self.range.0) * length
    }

    /// What `action` asks about these files.
    pub fn rows(&self, action: Action, files: &[PathBuf], kind: Kind) -> Vec<Row> {
        use Control::{Menu, Segments};
        let one = |label, control| Row::Option(label, vec![control]);
        match action {
            Action::Compress => {
                let by_size = self.chosen(Choice::By, kind) == 1;
                let how = match (by_size, kind) {
                    (true, _) => Some(one("Target size", Menu(Choice::Target))),
                    (false, Kind::Pdf) => Some(one("Quality", Segments(Choice::PdfQuality))),
                    (false, Kind::Audio) => Some(one("Bitrate", Menu(Choice::Bitrate))),
                    (false, Kind::Video) => Some(one("Video quality", Control::Quality)),
                    (false, Kind::Image | Kind::Other) => Some(one("Image quality", Control::Quality)),
                };
                let more = match kind {
                    Kind::Image => vec![
                        one("Image format", Menu(Choice::ImageFormat)),
                        one("Largest side", Menu(Choice::LargestSide)),
                    ],
                    Kind::Video => vec![one("Resolution", Menu(Choice::Resolution))],
                    Kind::Audio | Kind::Pdf | Kind::Other => Vec::new(),
                };
                let first = one("Compress by", Segments(Choice::By));
                std::iter::once(first).chain(how).chain(more).collect()
            }
            Action::Convert => {
                let dots = (kind == Kind::Pdf).then(|| one("Resolution", Menu(Choice::PageDots)));
                let to = one("Convert to", Menu(Choice::ConvertTo));
                std::iter::once(to).chain(dots).collect()
            }
            Action::Resize => {
                let how = match self.chosen(Choice::ResizeBy, kind) {
                    0 => one("Largest side", Menu(Choice::ResizeSide)),
                    1 => one("Scale", Menu(Choice::Percent)),
                    _ => Row::Option(
                        "Size",
                        vec![
                            Control::Field(Field::Width),
                            Control::Words("×"),
                            Control::Field(Field::Height),
                            Segments(Choice::Fit),
                        ],
                    ),
                };
                vec![one("Resize by", Segments(Choice::ResizeBy)), how]
            }
            Action::Trim => vec![Row::Range, one("Cut", Segments(Choice::Exactness))],
            Action::MakeGif => vec![
                Row::Range,
                one("Frame rate", Segments(Choice::FramesPerSecond)),
                one("Width", Segments(Choice::GifWidth)),
            ],
            Action::Rotate => vec![one("Rotate", Segments(Choice::Turn))],
            Action::RemoveBackground => vec![note("Runs on this computer. Nothing is uploaded.")],
            Action::RemoveMetadata if kind == Kind::Image => vec![Row::Note(
                "Removes the location, camera details and dates. JPEG and PNG keep every pixel as it was.".into(),
                2,
            )],
            Action::RemoveMetadata => vec![note("Removes the location, device and dates the file carries.")],
            Action::CombinePdf => vec![
                one("Page size", Menu(Choice::PageSize)),
                note("Pages follow the order of the files above."),
            ],
            Action::Zip => vec![Row::Option(
                "Name",
                vec![Control::Field(Field::ZipName), Control::Words(".zip")],
            )],
            Action::Rename => vec![
                one("New name", Control::Field(Field::Rename)),
                note(renamed(files, self.typed(Field::Rename))),
            ],
        }
    }
}

/// An end of the range over a clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Start,
    Finish,
}

fn note(text: impl Into<String>) -> Row {
    Row::Note(text.into(), 1)
}

/// What the files will be called, or what is wrong with that name.
fn renamed(files: &[PathBuf], name: &str) -> String {
    if let Some(problem) = name_problem(name) {
        return problem.into();
    }
    match rename_targets(files, name, 1).as_slice() {
        [] => String::new(),
        [only] => only.clone(),
        [first, .., last] => format!("{first} … {last}"),
    }
}

/// A file's name, as shown.
pub fn name(path: &Path) -> String {
    path.file_name()
        .map_or(String::new(), |name| name.to_string_lossy().into_owned())
}
