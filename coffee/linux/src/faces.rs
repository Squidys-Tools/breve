//! Coffee names a font as a page's stylesheet would. This finds the one it means.

use std::process::Command;
use std::thread;

use cosmic_text::fontdb::{Database, Query};
use cosmic_text::{
    Attrs, AttrsOwned, Buffer, Family, FeatureTag, FontFeatures, FontSystem, LetterSpacing,
    Metrics, Shaping, Style, Weight, Wrap,
};

/// What Coffee calls both its plain digits and its typewriter font on a page. breve only ever wants the digits.
const DIGITS: &str = "ui-monospace";
const SYSTEM: &str = "system-ui";

/// Start finding the system's fonts, which takes longer than all else there is to do before the first frame, and give what
/// waits for them.
pub fn load() -> Box<dyn FnOnce() -> FontSystem> {
    let finding = thread::spawn(|| {
        let chosen = thread::spawn(chosen);
        let mut fonts = FontSystem::new();
        if let Some(name) = chosen.join().ok().flatten() {
            fonts.db_mut().set_sans_serif_family(name);
        }
        fonts
    });
    Box::new(|| finding.join().unwrap_or_else(|_| FontSystem::new()))
}

/// The font this desktop writes its own words in.
fn chosen() -> Option<String> {
    let found = Command::new("fc-match")
        .args(["--format", "%{family[0]}", "sans-serif"])
        .output();
    let name = String::from_utf8(found.ok()?.stdout).ok()?;
    (!name.is_empty()).then_some(name)
}

/// The weight of this family's nearest to `weight`. Asked for one that a family of separate files does not have, the shaper
/// would sooner take another family's.
fn nearest(family: Family<'_>, weight: u16, style: Style, fonts: &Database) -> Weight {
    let wanted = Weight(weight);
    let name = fonts.family_name(&family);
    let mut weights = (fonts.faces())
        .filter(|face| face.families.iter().any(|(family, _)| family == name))
        .map(|face| face.weight);
    let first = weights.next();
    if weights.all(|weight| Some(weight) == first) {
        // One weight is as likely one file that holds them all.
        return wanted;
    }
    let query = Query {
        families: &[family],
        weight: wanted,
        style,
        ..Query::default()
    };
    (fonts.query(&query))
        .and_then(|id| fonts.face(id))
        .map_or(wanted, |face| face.weight)
}

/// One font at one size.
pub struct Face {
    attrs: AttrsOwned,
    pub size: f32,
    /// How far its line reaches above and below where the letters stand.
    pub ascent: f32,
    pub descent: f32,
}

impl Face {
    /// `css` as in `italic 600 13px "Inter", system-ui`.
    pub fn parse(css: &str, fonts: &mut FontSystem) -> Self {
        let (italic, rest) = match css.strip_prefix("italic ") {
            Some(rest) => (true, rest),
            None => (false, css),
        };
        let mut words = rest.splitn(3, ' ');
        let weight = words.next().and_then(|word| word.parse().ok());
        let size = words
            .next()
            .and_then(|word| word.strip_suffix("px")?.parse().ok());
        let first = words.next().unwrap_or_default().split(',').next();
        let name = first.unwrap_or_default().trim_matches(['"', ' ']);
        let style = if italic { Style::Italic } else { Style::Normal };
        let family = match name {
            SYSTEM | DIGITS | "" => Family::SansSerif,
            name => Family::Name(name),
        };
        let mut attrs = Attrs::new()
            .weight(nearest(family, weight.unwrap_or(400), style, fonts.db()))
            .style(style)
            .family(family);
        if name == DIGITS {
            let mut even = FontFeatures::new();
            even.enable(FeatureTag::new(b"tnum"));
            attrs = attrs.font_features(even);
        }
        let mut face = Self {
            attrs: AttrsOwned::new(&attrs),
            size: size.unwrap_or(13.0),
            ascent: 0.0,
            descent: 0.0,
        };
        let line = face.lay_out("x", 0.0, fonts);
        let ends = line.layout_runs().next().and_then(|run| {
            let glyph = run.glyphs.first()?;
            let font = fonts.get_font(glyph.font_id, glyph.font_weight)?;
            let metrics = font.metrics();
            let em = face.size / f32::from(metrics.units_per_em);
            Some((metrics.ascent * em, -metrics.descent * em))
        });
        (face.ascent, face.descent) = ends.unwrap_or((face.size * 0.9, face.size * 0.25));
        face
    }

    /// One line of `words`, shaped.
    pub fn lay_out(&self, words: &str, tracking: f32, fonts: &mut FontSystem) -> Buffer {
        let mut buffer = Buffer::new(fonts, Metrics::new(self.size, self.size));
        let mut attrs = self.attrs.as_attrs();
        if tracking != 0.0 {
            attrs.letter_spacing_opt = Some(LetterSpacing(tracking / self.size));
        }
        buffer.set_wrap(Wrap::None);
        buffer.set_size(None, None);
        buffer.set_text(words, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(fonts, false);
        buffer
    }
}
