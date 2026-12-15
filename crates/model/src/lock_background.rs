//! What the lock screen has behind it: the choice, as it is saved, and the colours a photo
//! gives a gradient.

/// Where the picture behind the clock comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Background {
    /// The player's cover, blurred; a quiet gradient while nothing plays.
    Cover,
    /// A gradient whose colours are picked from a photo.
    Gradient(String),
    /// The photo itself.
    Photo(String),
    /// A short video, looped.
    Video(String),
}

impl Background {
    /// The saved spelling: `cover`, or `gradient:`, `photo:` or `video:` and a path.
    pub fn spec(&self) -> String {
        match self {
            Background::Cover => "cover".to_owned(),
            Background::Gradient(path) => format!("gradient:{path}"),
            Background::Photo(path) => format!("photo:{path}"),
            Background::Video(path) => format!("video:{path}"),
        }
    }

    /// What `spec` made, or `Cover` for anything it doesn't know.
    pub fn parse(spec: &str) -> Self {
        let Some((kind, path)) = spec.split_once(':') else {
            return Background::Cover;
        };
        if path.is_empty() {
            return Background::Cover;
        }
        match kind {
            "gradient" => Background::Gradient(path.to_owned()),
            "photo" => Background::Photo(path.to_owned()),
            "video" => Background::Video(path.to_owned()),
            _ => Background::Cover,
        }
    }

    /// How dark the veil over it is (0 to 255), so white text reads on whatever it is.
    pub fn veil(&self) -> u8 {
        match self {
            Background::Cover => 105,
            Background::Gradient(_) => 40,
            Background::Photo(_) | Background::Video(_) => 95,
        }
    }
}

/// The four kinds of background, whatever file they use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Cover,
    Gradient,
    Photo,
    Video,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Cover, Kind::Gradient, Kind::Photo, Kind::Video];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Cover => "Cover",
            Kind::Gradient => "Gradient",
            Kind::Photo => "Photo",
            Kind::Video => "Video",
        }
    }
}

/// Extensions FFmpeg plays: an animated GIF is a video here.
const VIDEOS: [&str; 8] = ["mp4", "m4v", "mov", "mkv", "webm", "avi", "gif", "ogv"];

/// Whether `path` names a video, going by its extension.
pub fn is_video(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, ext)| VIDEOS.iter().any(|video| ext.eq_ignore_ascii_case(video)))
}

impl Background {
    pub fn kind(&self) -> Kind {
        match self {
            Background::Cover => Kind::Cover,
            Background::Gradient(_) => Kind::Gradient,
            Background::Photo(_) => Kind::Photo,
            Background::Video(_) => Kind::Video,
        }
    }

    /// The kind `kind`, with the file it uses: the last picture for a gradient or a photo, the
    /// last video for a video. `None` while that file hasn't been chosen yet.
    pub fn of_kind(kind: Kind, picture: Option<&str>, video: Option<&str>) -> Option<Self> {
        let own = |path: Option<&str>| path.filter(|path| !path.is_empty()).map(str::to_owned);
        match kind {
            Kind::Cover => Some(Background::Cover),
            Kind::Gradient => own(picture).map(Background::Gradient),
            Kind::Photo => own(picture).map(Background::Photo),
            Kind::Video => own(video).map(Background::Video),
        }
    }

    /// What choosing `path` makes of the background, for a person who asked for `wanted` (the
    /// kind they are on, if they asked for none): a video plays; any other file is a gradient's
    /// colours if a gradient was wanted, and is otherwise shown as it is.
    pub fn choosing(&self, path: &str, wanted: Option<Kind>) -> Self {
        match (is_video(path), wanted.unwrap_or_else(|| self.kind())) {
            (true, _) => Background::Video(path.to_owned()),
            (false, Kind::Gradient) => Background::Gradient(path.to_owned()),
            (false, Kind::Cover | Kind::Photo | Kind::Video) => Background::Photo(path.to_owned()),
        }
    }
}

/// How dark a veil lies over the background, so the words read on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dim {
    /// What suits the kind of background.
    Auto,
    None,
    Light,
    Medium,
    Strong,
}

impl Dim {
    pub const ALL: [Dim; 5] = [Dim::Auto, Dim::None, Dim::Light, Dim::Medium, Dim::Strong];

    pub fn label(self) -> &'static str {
        match self {
            Dim::Auto => "Auto",
            Dim::None => "None",
            Dim::Light => "Light",
            Dim::Medium => "Medium",
            Dim::Strong => "Strong",
        }
    }

    /// Spelled as it is saved.
    pub fn id(self) -> &'static str {
        match self {
            Dim::Auto => "auto",
            Dim::None => "none",
            Dim::Light => "light",
            Dim::Medium => "medium",
            Dim::Strong => "strong",
        }
    }

    /// What `id` spelled, or `Auto`.
    pub fn parse(id: &str) -> Self {
        Dim::ALL
            .into_iter()
            .find(|dim| dim.id() == id)
            .unwrap_or(Dim::Auto)
    }

    /// The veil's darkness (0 to 255) over `background`.
    pub fn veil(self, background: &Background) -> u8 {
        match self {
            Dim::Auto => background.veil(),
            Dim::None => 0,
            Dim::Light => 45,
            Dim::Medium => 95,
            Dim::Strong => 150,
        }
    }
}

/// Frames a second a video is played at: fewer is cheaper.
pub const FRAME_RATES: [u32; 3] = [10, 15, 30];
pub const DEFAULT_RATE: u32 = 15;

/// Minutes without a touch after which a video holds still (0: never), until the next touch.
pub const PAUSES: [u32; 3] = [0, 1, 5];
pub const DEFAULT_PAUSE: u32 = 5;

/// `text` as one of `choices`, or `default`.
pub fn number_of(text: Option<&str>, choices: &[u32], default: u32) -> u32 {
    text.and_then(|text| text.trim().parse().ok())
        .filter(|number| choices.contains(number))
        .unwrap_or(default)
}

/// Colours closer than this (in RGB steps) count as one when picking a palette.
const APART: i32 = 70;

/// The four colours that stand for a picture, vivid ones first: the most common colours, each
/// well apart from the others, with colourful ones counting for more than grey ones.
pub fn palette(pixels: impl Iterator<Item = [u8; 3]>) -> [[u8; 3]; 4] {
    // 4 bits a channel: close shades share a bucket.
    let mut buckets = vec![([0u64; 3], 0.0f64); 4096];
    for [r, g, b] in pixels {
        let index = usize::from(r >> 4) << 8 | usize::from(g >> 4) << 4 | usize::from(b >> 4);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let saturation = f64::from(max - min) / f64::from(max.max(1));
        let weight = 1.0 + 3.0 * saturation;
        let (sum, total) = &mut buckets[index];
        for (sum, value) in sum.iter_mut().zip([r, g, b]) {
            *sum += (f64::from(value) * weight) as u64;
        }
        *total += weight;
    }
    let mut ranked: Vec<([u8; 3], f64)> = buckets
        .into_iter()
        .filter(|(_, total)| *total > 0.0)
        .map(|(sum, total)| (sum.map(|sum| (sum as f64 / total).round() as u8), total))
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));

    let mut chosen: Vec<[u8; 3]> = Vec::with_capacity(4);
    // Colours that are too alike are skipped, then looser ones allowed, so a plain picture
    // still gives something.
    for apart in [APART, APART / 2] {
        for (colour, _) in &ranked {
            if chosen.len() == 4 {
                break;
            }
            if chosen.iter().all(|kept| distance(*kept, *colour) >= apart) {
                chosen.push(*colour);
            }
        }
    }
    if chosen.is_empty() {
        chosen.push([24, 26, 40]);
    }
    std::array::from_fn(|i| chosen[i % chosen.len()])
}

fn distance(a: [u8; 3], b: [u8; 3]) -> i32 {
    a.iter()
        .zip(b)
        .map(|(a, b)| (i32::from(*a) - i32::from(b)).abs())
        .max()
        .unwrap_or(0)
}

fn brightness([r, g, b]: [u8; 3]) -> u32 {
    u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b)
}

/// The palette set on a screen's corners, lightest at the top left and darkest at the bottom
/// right: top left, top right, bottom left, bottom right.
pub fn corners(palette: [[u8; 3]; 4]) -> [[u8; 3]; 4] {
    let mut sorted = palette;
    sorted.sort_by_key(|colour| std::cmp::Reverse(brightness(*colour)));
    let [lightest, light, dark, darkest] = sorted;
    [lightest, light, dark, darkest]
}

/// The colour at (`x`, `y`), each 0 to 1 across the screen, blending the four corners smoothly.
pub fn mesh(corners: [[u8; 3]; 4], x: f32, y: f32) -> [u8; 3] {
    let ease = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let (x, y) = (ease(x), ease(y));
    std::array::from_fn(|channel| {
        let at = |i: usize| f32::from(corners[i][channel]);
        let top = at(0) + (at(1) - at(0)) * x;
        let bottom = at(2) + (at(3) - at(2)) * x;
        (top + (bottom - top) * y).round() as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_survives_being_saved() {
        for background in [
            Background::Cover,
            Background::Gradient("/home/a b/sky.jpg".into()),
            Background::Photo("/p/c:d.png".into()),
            Background::Video("/v/loop.mp4".into()),
        ] {
            assert_eq!(Background::parse(&background.spec()), background);
        }
    }

    #[test]
    fn videos_are_known_by_their_extension() {
        assert!(is_video("/v/Loop.MP4"));
        assert!(is_video("a.b.webm"));
        assert!(is_video("/x/anim.gif"));
        assert!(!is_video("/p/photo.jpg"));
        assert!(!is_video("/p/mp4"));
    }

    #[test]
    fn choosing_a_file_follows_the_kind_wanted_and_the_file() {
        let gradient = Background::Gradient("/a.jpg".into());
        assert_eq!(
            gradient.choosing("/b.png", None),
            Background::Gradient("/b.png".into())
        );
        assert_eq!(
            gradient.choosing("/c.mp4", None),
            Background::Video("/c.mp4".into())
        );
        for before in [Background::Cover, Background::Photo("/a.jpg".into())] {
            assert_eq!(
                before.choosing("/b.png", None),
                Background::Photo("/b.png".into())
            );
        }
        // A video asked for, and a picture given, is a picture.
        let video = Background::Video("/v.mp4".into());
        assert_eq!(
            video.choosing("/b.png", None),
            Background::Photo("/b.png".into())
        );
        assert_eq!(
            Background::Cover.choosing("/b.png", Some(Kind::Gradient)),
            Background::Gradient("/b.png".into())
        );
        assert_eq!(
            Background::Cover.choosing("/c.webm", Some(Kind::Photo)),
            Background::Video("/c.webm".into())
        );
    }

    #[test]
    fn a_kind_without_its_file_is_not_a_background_yet() {
        assert_eq!(
            Background::of_kind(Kind::Cover, None, None),
            Some(Background::Cover)
        );
        assert_eq!(Background::of_kind(Kind::Photo, None, Some("/v.mp4")), None);
        assert_eq!(Background::of_kind(Kind::Video, Some("/p.jpg"), None), None);
        assert_eq!(Background::of_kind(Kind::Video, Some(""), Some("")), None);
        assert_eq!(
            Background::of_kind(Kind::Gradient, Some("/p.jpg"), Some("/v.mp4")),
            Some(Background::Gradient("/p.jpg".into()))
        );
        assert_eq!(
            Background::of_kind(Kind::Video, Some("/p.jpg"), Some("/v.mp4")),
            Some(Background::Video("/v.mp4".into()))
        );
    }

    #[test]
    fn dimming_is_saved_by_name_and_auto_follows_the_background() {
        for dim in Dim::ALL {
            assert_eq!(Dim::parse(dim.id()), dim);
        }
        assert_eq!(Dim::parse("garbage"), Dim::Auto);
        assert_eq!(Dim::Auto.veil(&Background::Cover), 105);
        assert_eq!(Dim::Auto.veil(&Background::Gradient("g".into())), 40);
        assert_eq!(Dim::None.veil(&Background::Cover), 0);
        assert!(Dim::Light.veil(&Background::Cover) < Dim::Strong.veil(&Background::Cover));
    }

    #[test]
    fn numbers_outside_the_choices_fall_back() {
        assert_eq!(number_of(Some("30"), &FRAME_RATES, DEFAULT_RATE), 30);
        assert_eq!(number_of(Some(" 10 "), &FRAME_RATES, DEFAULT_RATE), 10);
        assert_eq!(
            number_of(Some("24"), &FRAME_RATES, DEFAULT_RATE),
            DEFAULT_RATE
        );
        assert_eq!(
            number_of(Some("fast"), &FRAME_RATES, DEFAULT_RATE),
            DEFAULT_RATE
        );
        assert_eq!(number_of(None, &PAUSES, DEFAULT_PAUSE), DEFAULT_PAUSE);
    }

    #[test]
    fn what_is_not_understood_is_the_cover() {
        for spec in ["", "photo", "photo:", "slideshow:/x", ":/x"] {
            assert_eq!(Background::parse(spec), Background::Cover, "{spec:?}");
        }
    }

    #[test]
    fn a_two_colour_picture_gives_both_colours() {
        let red = [220, 30, 30];
        let blue = [20, 40, 200];
        let pixels = std::iter::repeat_n(red, 600).chain(std::iter::repeat_n(blue, 400));
        let colours = palette(pixels);
        assert!(
            colours.iter().any(|c| distance(*c, red) < 20),
            "{colours:?}"
        );
        assert!(
            colours.iter().any(|c| distance(*c, blue) < 20),
            "{colours:?}"
        );
    }

    #[test]
    fn a_small_vivid_patch_beats_a_large_grey_one() {
        let grey = [120, 120, 120];
        let orange = [240, 130, 20];
        let pixels = std::iter::repeat_n(grey, 700)
            .chain(std::iter::repeat_n([60, 60, 62], 400))
            .chain(std::iter::repeat_n(orange, 300));
        let colours = palette(pixels);
        assert_eq!(colours[0], orange);
    }

    #[test]
    fn shades_of_one_colour_are_not_four_colours() {
        let pixels = (0..200u8)
            .map(|i| [40 + i / 10, 90, 160 + i / 20])
            .chain(std::iter::repeat_n([250, 240, 10], 50));
        let colours = palette(pixels);
        let mut distinct = colours.to_vec();
        distinct.dedup();
        distinct.sort();
        distinct.dedup();
        assert_eq!(distinct.len(), 2, "{colours:?}");
    }

    #[test]
    fn a_flat_or_empty_picture_still_gives_four_colours() {
        assert_eq!(palette(std::iter::repeat_n([9, 9, 9], 50)), [[9, 9, 9]; 4]);
        assert_eq!(palette(std::iter::empty()), [[24, 26, 40]; 4]);
    }

    #[test]
    fn the_corners_run_from_light_to_dark() {
        let [tl, tr, bl, br] = corners([[10, 10, 10], [250, 250, 250], [90, 90, 90], [160; 3]]);
        assert_eq!([tl, tr, bl, br], [[250; 3], [160; 3], [90; 3], [10; 3]]);
    }

    #[test]
    fn the_mesh_meets_each_corner_and_blends_between() {
        let c = [[0, 0, 0], [200, 100, 0], [0, 100, 200], [200, 200, 200]];
        assert_eq!(mesh(c, 0.0, 0.0), c[0]);
        assert_eq!(mesh(c, 1.0, 0.0), c[1]);
        assert_eq!(mesh(c, 0.0, 1.0), c[2]);
        assert_eq!(mesh(c, 1.0, 1.0), c[3]);
        assert_eq!(mesh(c, 0.5, 0.0), [100, 50, 0]);
    }
}
