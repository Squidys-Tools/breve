//! A droplet's options: what it declares it can be set to (switches and choices), and the values
//! picked, kept as one value per droplet, `key=value` pairs split by `;`. A value saved by another
//! topsy that this one doesn't know, or a choice it no longer offers, reads as the default.

/// One option, as the droplet declares it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opt {
    /// Its name in the saved value: a lowercase word, never changed once shipped.
    pub key: &'static str,
    pub label: &'static str,
    /// What it does, in a line under the label.
    pub line: &'static str,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// On or off; `on` by default.
    Switch { on: bool },
    /// One of `choices`, `chosen` by default. A choice is saved by its label.
    Choice {
        choices: &'static [&'static str],
        chosen: usize,
    },
}

impl Kind {
    fn default(self) -> usize {
        match self {
            Kind::Switch { on } => usize::from(on),
            Kind::Choice { chosen, .. } => chosen,
        }
    }

    fn read(self, saved: &str) -> Option<usize> {
        match self {
            Kind::Switch { .. } => match saved {
                "on" => Some(1),
                "off" => Some(0),
                _ => None,
            },
            Kind::Choice { choices, .. } => choices.iter().position(|choice| *choice == saved),
        }
    }

    fn write(self, value: usize) -> &'static str {
        match self {
            Kind::Switch { .. } => ["off", "on"][usize::from(value != 0)],
            Kind::Choice { choices, .. } => choices.get(value).copied().unwrap_or_default(),
        }
    }

    /// How many values it can take.
    pub fn count(self) -> usize {
        match self {
            Kind::Switch { .. } => 2,
            Kind::Choice { choices, .. } => choices.len(),
        }
    }
}

/// The value of each of a droplet's options, in the order it declares them: a switch's is 0 or 1,
/// a choice's the index of the one chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Values {
    options: &'static [Opt],
    values: Vec<usize>,
}

impl Values {
    /// Every option at its default.
    pub fn defaults(options: &'static [Opt]) -> Self {
        let values = options.iter().map(|opt| opt.kind.default()).collect();
        Values { options, values }
    }

    /// Read a saved value against `options`; what it doesn't name stays at the default.
    pub fn parse(saved: &str, options: &'static [Opt]) -> Self {
        let mut values = Values::defaults(options);
        for pair in saved.split(';') {
            let Some((key, value)) = pair.split_once('=') else {
                continue;
            };
            if let Some(at) = options.iter().position(|opt| opt.key == key.trim())
                && let Some(read) = options[at].kind.read(value.trim())
            {
                values.values[at] = read;
            }
        }
        values
    }

    /// Only what differs from the default is kept, so a changed default reaches those who never
    /// picked.
    pub fn serialize(&self) -> String {
        let pairs: Vec<String> = (self.options.iter().zip(&self.values))
            .filter(|(opt, value)| opt.kind.default() != **value)
            .map(|(opt, value)| format!("{}={}", opt.key, opt.kind.write(*value)))
            .collect();
        pairs.join(";")
    }

    pub fn options(&self) -> &'static [Opt] {
        self.options
    }

    /// The value of the option `key`; 0 if there is none.
    pub fn get(&self, key: &str) -> usize {
        (self.options.iter().position(|opt| opt.key == key)).map_or(0, |at| self.values[at])
    }

    /// The value of the option at `at`, in declared order.
    pub fn at(&self, at: usize) -> usize {
        self.values.get(at).copied().unwrap_or_default()
    }

    pub fn is_on(&self, key: &str) -> bool {
        self.get(key) != 0
    }

    /// Set the option at `at` to `value`; false if it already was, or can't be.
    pub fn set(&mut self, at: usize, value: usize) -> bool {
        let Some(opt) = self.options.get(at) else {
            return false;
        };
        if value >= opt.kind.count() || self.values[at] == value {
            return false;
        }
        self.values[at] = value;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPTIONS: &[Opt] = &[
        Opt {
            key: "chime",
            label: "Chime",
            line: "",
            kind: Kind::Switch { on: true },
        },
        Opt {
            key: "units",
            label: "Units",
            line: "",
            kind: Kind::Choice {
                choices: &["Automatic", "Celsius", "Fahrenheit"],
                chosen: 0,
            },
        },
    ];

    #[test]
    fn nothing_saved_is_every_default() {
        let values = Values::parse("", OPTIONS);
        assert!(values.is_on("chime"));
        assert_eq!(values.get("units"), 0);
        assert_eq!(values.serialize(), "");
    }

    #[test]
    fn only_changes_are_saved_and_read_back() {
        let mut values = Values::defaults(OPTIONS);
        assert!(values.set(0, 0));
        assert!(values.set(1, 2));
        assert!(!values.set(1, 2), "already so");
        assert!(!values.set(1, 3), "no fourth choice");
        assert!(!values.set(2, 0), "no third option");
        let saved = values.serialize();
        assert_eq!(saved, "chime=off;units=Fahrenheit");
        assert_eq!(Values::parse(&saved, OPTIONS), values);
    }

    #[test]
    fn what_this_topsy_does_not_know_reads_as_the_default() {
        let values = Values::parse("units=Kelvin; chime = off ;colour=red;junk", OPTIONS);
        assert_eq!(values.get("units"), 0);
        assert!(!values.is_on("chime"));
        assert_eq!(values.get("colour"), 0);
    }
}
