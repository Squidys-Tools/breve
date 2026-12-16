//! Where a query means: a city of the zone database (`tokyo`, `sao paulo`), a nickname (`ldn`,
//! `sf`), a country with one time zone, or a zone abbreviation (`PST`, `CET`).

use std::collections::HashMap;

use jiff::tz::{TimeZone, TimeZoneDatabase};

/// Names the zone database doesn't spell, as their zone.
const ALIASES: &[(&str, &str)] = &[
    ("ldn", "Europe/London"),
    ("uk", "Europe/London"),
    ("england", "Europe/London"),
    ("britain", "Europe/London"),
    ("scotland", "Europe/London"),
    ("manchester", "Europe/London"),
    ("edinburgh", "Europe/London"),
    ("ireland", "Europe/Dublin"),
    ("nyc", "America/New_York"),
    ("ny", "America/New_York"),
    ("boston", "America/New_York"),
    ("washington", "America/New_York"),
    ("dc", "America/New_York"),
    ("miami", "America/New_York"),
    ("atlanta", "America/New_York"),
    ("philadelphia", "America/New_York"),
    ("sf", "America/Los_Angeles"),
    ("san francisco", "America/Los_Angeles"),
    ("la", "America/Los_Angeles"),
    ("seattle", "America/Los_Angeles"),
    ("san diego", "America/Los_Angeles"),
    ("san jose", "America/Los_Angeles"),
    ("portland", "America/Los_Angeles"),
    ("las vegas", "America/Los_Angeles"),
    ("california", "America/Los_Angeles"),
    ("dallas", "America/Chicago"),
    ("houston", "America/Chicago"),
    ("austin", "America/Chicago"),
    ("texas", "America/Chicago"),
    ("salt lake city", "America/Denver"),
    ("montreal", "America/Toronto"),
    ("ottawa", "America/Toronto"),
    ("calgary", "America/Edmonton"),
    ("rio", "America/Sao_Paulo"),
    ("rio de janeiro", "America/Sao_Paulo"),
    ("brazil", "America/Sao_Paulo"),
    ("japan", "Asia/Tokyo"),
    ("osaka", "Asia/Tokyo"),
    ("kyoto", "Asia/Tokyo"),
    ("china", "Asia/Shanghai"),
    ("beijing", "Asia/Shanghai"),
    ("shenzhen", "Asia/Shanghai"),
    ("india", "Asia/Kolkata"),
    ("delhi", "Asia/Kolkata"),
    ("new delhi", "Asia/Kolkata"),
    ("mumbai", "Asia/Kolkata"),
    ("bangalore", "Asia/Kolkata"),
    ("bengaluru", "Asia/Kolkata"),
    ("hyderabad", "Asia/Kolkata"),
    ("chennai", "Asia/Kolkata"),
    ("korea", "Asia/Seoul"),
    ("south korea", "Asia/Seoul"),
    ("vietnam", "Asia/Ho_Chi_Minh"),
    ("hanoi", "Asia/Ho_Chi_Minh"),
    ("saigon", "Asia/Ho_Chi_Minh"),
    ("thailand", "Asia/Bangkok"),
    ("philippines", "Asia/Manila"),
    ("indonesia", "Asia/Jakarta"),
    ("bali", "Asia/Makassar"),
    ("uae", "Asia/Dubai"),
    ("abu dhabi", "Asia/Dubai"),
    ("israel", "Asia/Jerusalem"),
    ("tel aviv", "Asia/Jerusalem"),
    ("turkey", "Europe/Istanbul"),
    ("germany", "Europe/Berlin"),
    ("munich", "Europe/Berlin"),
    ("frankfurt", "Europe/Berlin"),
    ("hamburg", "Europe/Berlin"),
    ("france", "Europe/Paris"),
    ("spain", "Europe/Madrid"),
    ("barcelona", "Europe/Madrid"),
    ("italy", "Europe/Rome"),
    ("milan", "Europe/Rome"),
    ("netherlands", "Europe/Amsterdam"),
    ("switzerland", "Europe/Zurich"),
    ("geneva", "Europe/Zurich"),
    ("sweden", "Europe/Stockholm"),
    ("norway", "Europe/Oslo"),
    ("denmark", "Europe/Copenhagen"),
    ("finland", "Europe/Helsinki"),
    ("poland", "Europe/Warsaw"),
    ("krakow", "Europe/Warsaw"),
    ("ukraine", "Europe/Kyiv"),
    ("kiev", "Europe/Kyiv"),
    ("greece", "Europe/Athens"),
    ("portugal", "Europe/Lisbon"),
    ("russia", "Europe/Moscow"),
    ("st petersburg", "Europe/Moscow"),
    ("egypt", "Africa/Cairo"),
    ("kenya", "Africa/Nairobi"),
    ("nigeria", "Africa/Lagos"),
    ("south africa", "Africa/Johannesburg"),
    ("cape town", "Africa/Johannesburg"),
    ("new zealand", "Pacific/Auckland"),
    ("nz", "Pacific/Auckland"),
    ("wellington", "Pacific/Auckland"),
    ("canberra", "Australia/Sydney"),
    ("singapore", "Asia/Singapore"),
    ("hong kong", "Asia/Hong_Kong"),
    ("taiwan", "Asia/Taipei"),
    ("pakistan", "Asia/Karachi"),
    ("argentina", "America/Argentina/Buenos_Aires"),
    ("peru", "America/Lima"),
    ("colombia", "America/Bogota"),
    ("chile", "America/Santiago"),
    ("hawaii", "Pacific/Honolulu"),
    ("alaska", "America/Anchorage"),
];

/// Zone abbreviations, as the zone they are most often meant for. A fixed abbreviation like
/// `PST` reads as Pacific time, whichever half of the year it is.
const ABBREVIATIONS: &[(&str, &str)] = &[
    ("utc", "UTC"),
    ("gmt", "Etc/GMT"),
    ("pst", "America/Los_Angeles"),
    ("pdt", "America/Los_Angeles"),
    ("pt", "America/Los_Angeles"),
    ("mst", "America/Denver"),
    ("mdt", "America/Denver"),
    ("cst", "America/Chicago"),
    ("cdt", "America/Chicago"),
    ("est", "America/New_York"),
    ("edt", "America/New_York"),
    ("et", "America/New_York"),
    ("bst", "Europe/London"),
    ("wet", "Europe/Lisbon"),
    ("cet", "Europe/Paris"),
    ("cest", "Europe/Paris"),
    ("eet", "Europe/Athens"),
    ("eest", "Europe/Athens"),
    ("msk", "Europe/Moscow"),
    ("ist", "Asia/Kolkata"),
    ("pkt", "Asia/Karachi"),
    ("ict", "Asia/Bangkok"),
    ("wib", "Asia/Jakarta"),
    ("sgt", "Asia/Singapore"),
    ("hkt", "Asia/Hong_Kong"),
    ("jst", "Asia/Tokyo"),
    ("kst", "Asia/Seoul"),
    ("awst", "Australia/Perth"),
    ("acst", "Australia/Adelaide"),
    ("aest", "Australia/Sydney"),
    ("aedt", "Australia/Sydney"),
    ("nzst", "Pacific/Auckland"),
    ("nzdt", "Pacific/Auckland"),
    ("hst", "Pacific/Honolulu"),
    ("akst", "America/Anchorage"),
];

/// A place found: its zone, and the name to show for it.
#[derive(Clone, Debug)]
pub(crate) struct Place {
    pub(crate) zone: TimeZone,
    pub(crate) name: String,
}

/// Every place name, folded, by its zone's IANA name and the name to show.
pub(crate) struct Places {
    database: TimeZoneDatabase,
    names: HashMap<String, (String, String)>,
}

impl Places {
    pub(crate) fn new() -> Places {
        let database = TimeZoneDatabase::bundled();
        let mut names = HashMap::new();
        for zone in database.available() {
            let zone = zone.as_str().to_string();
            if zone.starts_with("Etc/") || !zone.contains('/') {
                continue;
            }
            let Some(city) = zone.rsplit('/').next() else {
                continue;
            };
            let shown = city.replace('_', " ");
            names
                .entry(fold(&shown))
                .or_insert_with(|| (zone.clone(), shown));
        }
        for (alias, zone) in ALIASES {
            let shown = match alias.len() {
                0..=3 => zone.rsplit('/').next().unwrap_or(zone).replace('_', " "),
                _ => title(alias),
            };
            names.insert((*alias).to_string(), ((*zone).to_string(), shown));
        }
        for (abbreviation, zone) in ABBREVIATIONS {
            names.insert(
                (*abbreviation).to_string(),
                ((*zone).to_string(), abbreviation.to_ascii_uppercase()),
            );
        }
        Places { database, names }
    }

    /// The place `text` names, ignoring case and accents.
    pub(crate) fn find(&self, text: &str) -> Option<Place> {
        let (zone, name) = self.names.get(&fold(text.trim()))?;
        Some(Place {
            zone: self.database.get(zone).ok()?,
            name: name.clone(),
        })
    }
}

/// Lower case, accents off, and runs of spaces, dots and dashes as one space: `São Paulo` and
/// `sao-paulo` are both `sao paulo`, `St. Petersburg` is `st petersburg`.
pub(crate) fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for character in text.chars().flat_map(char::to_lowercase) {
        let plain = match character {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            '.' | '-' | '_' | ',' => ' ',
            other => other,
        };
        if plain == ' ' && (folded.is_empty() || folded.ends_with(' ')) {
            continue;
        }
        folded.push(plain);
    }
    folded.trim_end().to_string()
}

fn title(alias: &str) -> String {
    alias
        .split(' ')
        .map(|word| {
            let mut characters = word.chars();
            characters.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(characters).collect()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cities_nicknames_and_abbreviations_are_found() {
        let places = Places::new();
        let zone = |text: &str| {
            places
                .find(text)
                .and_then(|place| place.zone.iana_name().map(str::to_string))
        };
        assert_eq!(zone("tokyo").as_deref(), Some("Asia/Tokyo"));
        assert_eq!(zone("São Paulo").as_deref(), Some("America/Sao_Paulo"));
        assert_eq!(zone("new york").as_deref(), Some("America/New_York"));
        assert_eq!(zone("ldn").as_deref(), Some("Europe/London"));
        assert_eq!(zone("SF").as_deref(), Some("America/Los_Angeles"));
        assert_eq!(zone("PST").as_deref(), Some("America/Los_Angeles"));
        assert_eq!(zone("brisbane").as_deref(), Some("Australia/Brisbane"));
        assert_eq!(zone("nowhere"), None);
        assert_eq!(
            places.find("ldn").map(|place| place.name).as_deref(),
            Some("London")
        );
        assert_eq!(
            places.find("sao paulo").map(|place| place.name).as_deref(),
            Some("Sao Paulo")
        );
    }
}
