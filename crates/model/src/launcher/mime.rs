//! What kind of file a name is on Linux, by the desktop's own list (`shared-mime-info`), and the
//! names its icon may have in a theme.

use std::collections::HashMap;

/// The desktop's list of name endings, from its `globs2` and `generic-icons`.
#[derive(Default)]
pub struct Mimes {
    /// By what follows the first dot, in small letters: `tar.gz`.
    endings: HashMap<String, (u32, String)>,
    /// Whole names: `makefile`.
    names: HashMap<String, String>,
    icons: HashMap<String, String>,
}

impl Mimes {
    pub fn parse(globs: &str, icons: &str) -> Mimes {
        let mut mimes = Mimes::default();
        for line in globs.lines().filter(|line| !line.starts_with('#')) {
            let mut parts = line.splitn(4, ':');
            let (Some(weight), Some(mime), Some(glob)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let weight = weight.parse().unwrap_or(0);
            let glob = glob.to_lowercase();
            match glob.strip_prefix("*.") {
                Some(ending) if !ending.contains(['*', '?', '[']) => {
                    let known = mimes.endings.get(ending);
                    if known.is_none_or(|(least, _)| *least < weight) {
                        mimes
                            .endings
                            .insert(ending.to_owned(), (weight, mime.to_owned()));
                    }
                }
                None if !glob.contains(['*', '?', '[']) => {
                    mimes.names.entry(glob).or_insert_with(|| mime.to_owned());
                }
                Some(_) | None => {}
            }
        }
        mimes.icons = (icons.lines())
            .filter_map(|line| line.split_once(':'))
            .map(|(mime, icon)| (mime.to_owned(), icon.to_owned()))
            .collect();
        mimes
    }

    /// The kind of a file called `name`, by its longest known ending.
    pub fn of(&self, name: &str) -> Option<&str> {
        let name = name.to_lowercase();
        if let Some(mime) = self.names.get(&name) {
            return Some(mime);
        }
        (name.match_indices('.'))
            .find_map(|(at, _)| self.endings.get(&name[at + 1..]))
            .map(|(_, mime)| mime.as_str())
    }

    /// What a theme may call the icon of a kind, the closest first.
    pub fn icons(&self, mime: Option<&str>) -> Vec<String> {
        let mut icons = Vec::new();
        if let Some(mime) = mime {
            icons.push(mime.replace('/', "-"));
            icons.extend(self.icons.get(mime).cloned());
            let family = mime.split('/').next().unwrap_or(mime);
            icons.push(format!("{family}-x-generic"));
        }
        icons.push("text-x-generic".to_owned());
        icons
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_has_the_kind_of_its_longest_ending() {
        let mimes = Mimes::parse(
            "# made by update-mime-database\n\
             50:application/gzip:*.gz\n50:application/x-compressed-tar:*.tar.gz\n\
             40:text/x-other:*.rs\n50:text/rust:*.rs\n50:text/x-makefile:makefile\n\
             50:text/x-readme:readme*\n50:application/pdf:*.pdf\n",
            "application/pdf:x-office-document\n",
        );
        assert_eq!(
            mimes.of("Backup 1.2.TAR.gz"),
            Some("application/x-compressed-tar")
        );
        assert_eq!(mimes.of("notes.gz"), Some("application/gzip"));
        assert_eq!(mimes.of("main.rs"), Some("text/rust"));
        assert_eq!(mimes.of("Makefile"), Some("text/x-makefile"));
        assert_eq!(mimes.of("unknown"), None);
        assert_eq!(
            mimes.icons(mimes.of("a.pdf")),
            [
                "application-pdf",
                "x-office-document",
                "application-x-generic",
                "text-x-generic"
            ]
        );
        assert_eq!(mimes.icons(None), ["text-x-generic"]);
    }
}
