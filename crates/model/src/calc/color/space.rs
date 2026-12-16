//! A colour and its spaces: sRGB with alpha, and HSL, HSV, CMYK and OKLCH for reading and
//! writing it, with WCAG's relative luminance for contrast.

/// sRGB channels and alpha, each 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rgba {
    pub(crate) red: f64,
    pub(crate) green: f64,
    pub(crate) blue: f64,
    pub(crate) alpha: f64,
}

/// Hue in degrees, saturation and lightness 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hsl {
    pub(crate) hue: f64,
    pub(crate) saturation: f64,
    pub(crate) lightness: f64,
}

impl Rgba {
    pub(crate) fn from_hex(hex: u32, alpha: f64) -> Rgba {
        let channel = |shift: u32| f64::from((hex >> shift) & 0xff) / 255.0;
        Rgba {
            red: channel(16),
            green: channel(8),
            blue: channel(0),
            alpha,
        }
    }

    pub(crate) fn bytes(self) -> [u8; 4] {
        [self.red, self.green, self.blue, self.alpha]
            .map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8)
    }

    /// `#12f999`, or `#12f99980` with alpha.
    pub(crate) fn hex(self) -> String {
        let [red, green, blue, alpha] = self.bytes();
        match alpha {
            255 => format!("#{red:02x}{green:02x}{blue:02x}"),
            alpha => format!("#{red:02x}{green:02x}{blue:02x}{alpha:02x}"),
        }
    }

    pub(crate) fn rgb(self) -> String {
        let [red, green, blue, _] = self.bytes();
        match self.alpha < 1.0 {
            true => format!("rgb({red} {green} {blue} / {}%)", percent(self.alpha)),
            false => format!("rgb({red}, {green}, {blue})"),
        }
    }

    pub(crate) fn hsl_text(self) -> String {
        let hsl = self.hsl();
        let base = format!(
            "hsl({} {}% {}%",
            round(hsl.hue, 0),
            percent(hsl.saturation),
            percent(hsl.lightness)
        );
        match self.alpha < 1.0 {
            true => format!("{base} / {}%)", percent(self.alpha)),
            false => format!("{base})"),
        }
    }

    pub(crate) fn hsv_text(self) -> String {
        let max = self.red.max(self.green).max(self.blue);
        let min = self.red.min(self.green).min(self.blue);
        let saturation = if max == 0.0 { 0.0 } else { (max - min) / max };
        format!(
            "hsv({} {}% {}%)",
            round(self.hsl().hue, 0),
            percent(saturation),
            percent(max)
        )
    }

    pub(crate) fn cmyk_text(self) -> String {
        let key = 1.0 - self.red.max(self.green).max(self.blue);
        let part = |channel: f64| match key >= 1.0 {
            true => 0.0,
            false => (1.0 - channel - key) / (1.0 - key),
        };
        format!(
            "cmyk({}% {}% {}% {}%)",
            percent(part(self.red)),
            percent(part(self.green)),
            percent(part(self.blue)),
            percent(key)
        )
    }

    /// CSS's `oklch(L C H)`, through linear sRGB and OKLab.
    pub(crate) fn oklch_text(self) -> String {
        let [red, green, blue] = [self.red, self.green, self.blue].map(linear);
        let l = (0.412_221_470_8 * red + 0.536_332_536_3 * green + 0.051_445_992_9 * blue).cbrt();
        let m = (0.211_903_498_2 * red + 0.680_699_545_1 * green + 0.107_396_956_6 * blue).cbrt();
        let s = (0.088_302_461_9 * red + 0.281_718_837_6 * green + 0.629_978_700_5 * blue).cbrt();
        let lightness = 0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s;
        let a = 1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s;
        let b = 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s;
        let chroma = (a * a + b * b).sqrt();
        let hue = if chroma < 1e-4 {
            0.0
        } else {
            b.atan2(a).to_degrees().rem_euclid(360.0)
        };
        format!(
            "oklch({}% {} {})",
            round(lightness * 100.0, 2),
            round(chroma, 4),
            round(hue, 2)
        )
    }

    pub(crate) fn hsl(self) -> Hsl {
        let max = self.red.max(self.green).max(self.blue);
        let min = self.red.min(self.green).min(self.blue);
        let lightness = (max + min) / 2.0;
        let delta = max - min;
        if delta == 0.0 {
            return Hsl {
                hue: 0.0,
                saturation: 0.0,
                lightness,
            };
        }
        let saturation = delta / (1.0 - (2.0 * lightness - 1.0).abs());
        let hue = if max == self.red {
            60.0 * ((self.green - self.blue) / delta).rem_euclid(6.0)
        } else if max == self.green {
            60.0 * ((self.blue - self.red) / delta + 2.0)
        } else {
            60.0 * ((self.red - self.green) / delta + 4.0)
        };
        Hsl {
            hue,
            saturation,
            lightness,
        }
    }

    pub(crate) fn from_hsl(hsl: Hsl, alpha: f64) -> Rgba {
        let saturation = hsl.saturation.clamp(0.0, 1.0);
        let lightness = hsl.lightness.clamp(0.0, 1.0);
        let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
        let hue = hsl.hue.rem_euclid(360.0) / 60.0;
        let second = chroma * (1.0 - (hue.rem_euclid(2.0) - 1.0).abs());
        let (red, green, blue) = match hue as u8 {
            0 => (chroma, second, 0.0),
            1 => (second, chroma, 0.0),
            2 => (0.0, chroma, second),
            3 => (0.0, second, chroma),
            4 => (second, 0.0, chroma),
            _ => (chroma, 0.0, second),
        };
        let lift = lightness - chroma / 2.0;
        Rgba {
            red: red + lift,
            green: green + lift,
            blue: blue + lift,
            alpha,
        }
    }

    /// WCAG's relative luminance.
    pub(crate) fn luminance(self) -> f64 {
        0.2126 * linear(self.red) + 0.7152 * linear(self.green) + 0.0722 * linear(self.blue)
    }
}

fn linear(channel: f64) -> f64 {
    if channel <= 0.040_45 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

/// `fraction` as a percentage to one decimal, without a trailing `.0`.
pub(crate) fn percent(fraction: f64) -> String {
    round(fraction * 100.0, 1)
}

pub(crate) fn round(number: f64, places: i32) -> String {
    let scale = 10f64.powi(places);
    let rounded = (number * scale).round() / scale;
    let text = format!("{rounded}");
    if text == "-0" { "0".to_string() } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_reads_in_every_space() {
        let color = Rgba::from_hex(0x12f999, 1.0);
        assert_eq!(color.hex(), "#12f999");
        assert_eq!(color.rgb(), "rgb(18, 249, 153)");
        assert_eq!(color.hsl_text(), "hsl(155 95.1% 52.4%)");
        assert_eq!(color.cmyk_text(), "cmyk(92.8% 0% 38.6% 2.4%)");
        assert_eq!(
            Rgba::from_hex(0xff0000, 1.0).oklch_text(),
            "oklch(62.8% 0.2577 29.23)"
        );
    }

    #[test]
    fn hsl_round_trips() {
        let color = Rgba::from_hex(0x663399, 1.0);
        assert_eq!(Rgba::from_hsl(color.hsl(), 1.0).hex(), "#663399");
    }
}
