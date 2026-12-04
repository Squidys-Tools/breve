//! Which of the exe's icons to show: the user's choice of dark, light, or whichever suits the
//! taskbar. A development build carries one icon only, so it shows that whatever was chosen.

use crate::app_icon::Style;

/// The icon resources a release carries (`app_icon::resources`).
pub const DARK: u16 = 1;
pub const LIGHT: u16 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    /// Dark on a dark taskbar, light on a light one.
    #[default]
    Auto,
    Dark,
    Light,
}

impl Choice {
    pub const ALL: [Choice; 3] = [Choice::Auto, Choice::Dark, Choice::Light];

    pub fn label(self) -> &'static str {
        match self {
            Choice::Auto => "Auto",
            Choice::Dark => "Dark",
            Choice::Light => "Light",
        }
    }

    /// As it is saved; `None` for the default, which is saved as no value at all.
    pub fn saved(self) -> Option<&'static str> {
        match self {
            Choice::Auto => None,
            Choice::Dark => Some("dark"),
            Choice::Light => Some("light"),
        }
    }

    /// Read back from [`saved`](Self::saved): anything else is the default.
    pub fn parse(saved: Option<&str>) -> Choice {
        match saved {
            Some("dark") => Choice::Dark,
            Some("light") => Choice::Light,
            Some(_) | None => Choice::Auto,
        }
    }

    /// The style to draw.
    pub fn style(self, release: bool, light_taskbar: bool) -> Style {
        if !release {
            return Style::Dev;
        }
        match self {
            Choice::Auto => match light_taskbar {
                true => Style::Light,
                false => Style::Dark,
            },
            Choice::Dark => Style::Dark,
            Choice::Light => Style::Light,
        }
    }

    /// The icon resource to show.
    pub fn resource(self, release: bool, light_taskbar: bool) -> u16 {
        match self.style(release, light_taskbar) {
            Style::Dark | Style::Dev => DARK,
            Style::Light => LIGHT,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_follows_the_taskbar_and_a_dev_build_has_one_icon() {
        for light_taskbar in [false, true] {
            assert_eq!(Choice::Dark.resource(true, light_taskbar), DARK);
            assert_eq!(Choice::Light.resource(true, light_taskbar), LIGHT);
            for choice in Choice::ALL {
                assert_eq!(choice.resource(false, light_taskbar), DARK);
            }
        }
        assert_eq!(Choice::Auto.resource(true, false), DARK);
        assert_eq!(Choice::Auto.resource(true, true), LIGHT);
    }

    #[test]
    fn a_saved_choice_reads_back_and_anything_else_is_auto() {
        for choice in Choice::ALL {
            assert_eq!(Choice::parse(choice.saved()), choice);
        }
        assert_eq!(Choice::parse(Some("sepia")), Choice::Auto);
    }

    #[test]
    fn the_style_is_the_one_behind_the_chosen_resource() {
        for release in [false, true] {
            for light_taskbar in [false, true] {
                for choice in Choice::ALL {
                    let resource = choice.resource(release, light_taskbar);
                    let style = choice.style(release, light_taskbar);
                    assert!(
                        crate::app_icon::resources(release).contains(&(resource, style)),
                        "{choice:?} release {release}, light taskbar {light_taskbar}"
                    );
                }
            }
        }
    }
}
