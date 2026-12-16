//! Freedesktop desktop entries (`.desktop` files), the apps a Linux launcher lists: which ones
//! show, under what name, the command line their `Exec` key runs, and their desktop actions
//! (Firefox's New Private Window), which the launcher offers as quick actions.

/// What the launcher needs from one desktop entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub name: String,
    pub exec: String,
    pub icon: Option<String>,
    /// The directory to run it in (`Path`).
    pub dir: Option<String>,
    /// It runs in a terminal (`Terminal=true`).
    pub terminal: bool,
    /// Its desktop actions, in the order its `Actions` key lists them.
    pub actions: Vec<QuickAction>,
}

/// One `[Desktop Action …]` group: something else the app can start as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickAction {
    pub name: String,
    pub exec: String,
}

/// The group a line of the file is in.
enum Group {
    Entry,
    /// The last of `groups`.
    Action,
    Other,
}

/// The name and `Exec` of one group, with the best translated name seen so far.
#[derive(Default)]
struct Named {
    name: Option<String>,
    local: Option<(usize, String)>,
    exec: String,
}

impl Named {
    /// Takes `Name`, `Name[xx]` and `Exec`; false for any other key.
    fn take(&mut self, key: &str, value: &str, locale: Option<&str>) -> bool {
        match key {
            "Name" => self.name = Some(unescape(value)),
            "Exec" => self.exec = value.to_owned(),
            other => {
                let Some(rank) = locale.and_then(|locale| name_rank(other, locale)) else {
                    return false;
                };
                if self.local.as_ref().is_none_or(|(best, _)| rank < *best) {
                    self.local = Some((rank, unescape(value)));
                }
            }
        }
        true
    }

    fn name(self) -> Option<(String, String)> {
        let name = self.local.map(|(_, name)| name).or(self.name)?;
        Some((name, self.exec))
    }
}

/// The app an entry describes, if it is one to list on `desktops` (`XDG_CURRENT_DESKTOP`'s
/// names): an application, shown, with something to run. `locale` (like `de_DE`) picks a
/// translated name when there is one.
pub fn parse(text: &str, desktops: &[&str], locale: Option<&str>) -> Option<App> {
    let mut group = Group::Other;
    let mut entry = Named::default();
    let mut icon = None;
    let mut dir = None;
    let mut terminal = false;
    let mut listed = true;
    let mut action_ids: Vec<String> = Vec::new();
    let mut groups: Vec<(String, Named)> = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(header) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            group = if header == "Desktop Entry" {
                Group::Entry
            } else if let Some(id) = header.strip_prefix("Desktop Action ") {
                groups.push((id.to_owned(), Named::default()));
                Group::Action
            } else {
                Group::Other
            };
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match group {
            Group::Other => {}
            Group::Action => {
                if let Some((_, named)) = groups.last_mut() {
                    named.take(key, value, locale);
                }
            }
            Group::Entry => {
                if entry.take(key, value, locale) {
                    continue;
                }
                match key {
                    "Type" => listed &= value == "Application",
                    "NoDisplay" | "Hidden" => listed &= value != "true",
                    "Terminal" => terminal = value == "true",
                    "OnlyShowIn" => {
                        listed &= list(value).any(|desktop| desktops.contains(&desktop));
                    }
                    "NotShowIn" => {
                        listed &= !list(value).any(|desktop| desktops.contains(&desktop));
                    }
                    "Icon" if !value.is_empty() => icon = Some(value.to_owned()),
                    "Path" if !value.is_empty() => dir = Some(value.to_owned()),
                    "Actions" => action_ids = list(value).map(str::to_owned).collect(),
                    _ => {}
                }
            }
        }
    }
    let (name, exec) = entry.name()?;
    let mut actions = Vec::new();
    for id in action_ids {
        let Some(at) = groups.iter().position(|(group, _)| *group == id) else {
            continue;
        };
        let (_, named) = groups.swap_remove(at);
        if let Some((name, exec)) = named.name()
            && !exec.is_empty()
        {
            actions.push(QuickAction { name, exec });
        }
    }
    let app = App {
        name,
        exec,
        icon,
        dir,
        terminal,
        actions,
    };
    (listed && !app.exec.is_empty()).then_some(app)
}

/// Terminals to look for when `$TERMINAL` is unset, the desktops' own first.
pub const TERMINALS: [&str; 12] = [
    "xdg-terminal-exec",
    "kgx",
    "ptyxis",
    "gnome-terminal",
    "konsole",
    "xfce4-terminal",
    "foot",
    "kitty",
    "alacritty",
    "wezterm",
    "ghostty",
    "xterm",
];

/// `line` run in `terminal` (a program name or path), with the words each terminal wants before
/// the command it runs.
pub fn in_terminal(terminal: &str, line: Vec<String>) -> Vec<String> {
    let program = terminal.rsplit('/').next().unwrap_or(terminal);
    let before: &[&str] = match program {
        "xdg-terminal-exec" | "foot" | "footclient" | "kitty" => &[],
        "kgx" | "ptyxis" | "gnome-terminal" => &["--"],
        "wezterm" => &["start", "--"],
        "xfce4-terminal" => &["-x"],
        _ => &["-e"],
    };
    std::iter::once(terminal.to_owned())
        .chain(before.iter().map(|word| (*word).to_owned()))
        .chain(line)
        .collect()
}

/// How closely `Name[xx_YY]` fits `locale`: 0 for the whole locale, 1 for its language alone.
fn name_rank(key: &str, locale: &str) -> Option<usize> {
    let wanted = key.strip_prefix("Name[")?.strip_suffix(']')?;
    let locale = locale.split(['.', '@']).next()?;
    let language = locale.split('_').next()?;
    if wanted == locale {
        Some(0)
    } else if wanted == language {
        Some(1)
    } else {
        None
    }
}

fn list(value: &str) -> impl Iterator<Item = &str> {
    value.split(';').filter(|item| !item.is_empty())
}

/// A string value's escapes: `\s`, `\n`, `\t`, `\r` and `\\`.
fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// The program and arguments `exec` runs with no files given: quoted arguments unquoted, the
/// file and URL codes dropped, `%c` the app's name, `%k` the entry's own path, and `%i` the
/// `--icon` pair when there is an icon.
pub fn command_line(exec: &str, name: &str, icon: Option<&str>, entry: &str) -> Vec<String> {
    let mut words = Vec::new();
    for word in split(&unescape(exec)) {
        match word.as_str() {
            "%f" | "%F" | "%u" | "%U" | "%d" | "%D" | "%n" | "%N" | "%v" | "%m" => {}
            "%i" => {
                if let Some(icon) = icon {
                    words.extend(["--icon".to_owned(), icon.to_owned()]);
                }
            }
            _ => words.push(expand(&word, name, entry)),
        }
    }
    words
}

/// A word's codes inside it (`--name=%c`), and `%%` as `%`.
fn expand(word: &str, name: &str, entry: &str) -> String {
    let mut out = String::with_capacity(word.len());
    let mut chars = word.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('%') => out.push('%'),
            Some('c') => out.push_str(name),
            Some('k') => out.push_str(entry),
            Some(_) | None => {}
        }
    }
    out
}

/// `Exec`'s words: split on spaces outside double quotes, where `\` escapes `"`, `` ` ``, `$`
/// and `\`.
fn split(exec: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut quoted = false;
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            '\\' if quoted => {
                if let Some(next) = chars.next() {
                    word.push(next);
                }
            }
            ' ' | '\t' if !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            other => {
                word.push(other);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIREFOX: &str = "[Desktop Entry]\nType=Application\nName=Firefox\nName[de]=Firefox-Browser\n\
        Exec=firefox %u\nIcon=firefox\n\n[Desktop Action new-window]\nName=New Window\nExec=firefox --new-window %u\n";

    #[test]
    fn an_app_is_read_with_its_translated_name() {
        let app = parse(FIREFOX, &[], Some("de_DE.UTF-8")).expect("listed");
        assert_eq!(app.name, "Firefox-Browser");
        assert_eq!(app.exec, "firefox %u");
        assert_eq!(app.icon.as_deref(), Some("firefox"));
        assert_eq!(
            parse(FIREFOX, &[], Some("fr_FR")).map(|app| app.name),
            Some("Firefox".into())
        );
    }

    #[test]
    fn desktop_actions_are_read_in_the_order_actions_lists_them() {
        let text = "[Desktop Entry]\nType=Application\nName=Firefox\nExec=firefox %u\n\
            Actions=private;new-window;missing;\n\n\
            [Desktop Action new-window]\nName=New Window\nName[de]=Neues Fenster\nExec=firefox --new-window %u\n\n\
            [Desktop Action private]\nName=New Private Window\nExec=firefox --private-window %u\n\n\
            [Desktop Action unlisted]\nName=Unlisted\nExec=firefox\n";
        let app = parse(text, &[], Some("de")).expect("listed");
        let names: Vec<&str> = app
            .actions
            .iter()
            .map(|action| action.name.as_str())
            .collect();
        assert_eq!(names, ["New Private Window", "Neues Fenster"]);
        assert_eq!(app.actions[0].exec, "firefox --private-window %u");
        assert_eq!(app.exec, "firefox %u");
        assert!(
            parse(FIREFOX, &[], None)
                .expect("listed")
                .actions
                .is_empty()
        );
    }

    #[test]
    fn a_terminal_app_is_listed_and_runs_in_a_terminal() {
        let text = "[Desktop Entry]\nType=Application\nName=htop\nExec=htop\nTerminal=true\n";
        assert!(parse(text, &[], None).expect("listed").terminal);
        let line = || vec!["htop".to_owned()];
        assert_eq!(in_terminal("foot", line()), ["foot", "htop"]);
        assert_eq!(
            in_terminal("/usr/bin/kgx", line()),
            ["/usr/bin/kgx", "--", "htop"]
        );
        assert_eq!(
            in_terminal("wezterm", line()),
            ["wezterm", "start", "--", "htop"]
        );
        assert_eq!(in_terminal("konsole", line()), ["konsole", "-e", "htop"]);
    }

    #[test]
    fn hidden_and_other_desktops_apps_are_not_listed() {
        let with =
            |extra: &str| format!("[Desktop Entry]\nType=Application\nName=A\nExec=a\n{extra}");
        assert!(parse(&with(""), &["sway"], None).is_some());
        assert!(parse(&with("NoDisplay=true"), &[], None).is_none());
        assert!(parse(&with("OnlyShowIn=GNOME;"), &["KDE"], None).is_none());
        assert!(parse(&with("OnlyShowIn=GNOME;KDE;"), &["KDE"], None).is_some());
        assert!(parse(&with("NotShowIn=KDE;"), &["KDE"], None).is_none());
        assert!(parse("[Desktop Entry]\nType=Link\nName=A\nExec=a\n", &[], None).is_none());
        assert!(parse("[Desktop Entry]\nType=Application\nName=A\n", &[], None).is_none());
    }

    #[test]
    fn exec_runs_without_files_and_keeps_quoted_words() {
        let line = command_line(
            r#""/opt/My App/run" --name=%c %i %U "a \\"b\\"" 100%%"#,
            "My App",
            Some("myapp"),
            "/x.desktop",
        );
        assert_eq!(
            line,
            [
                "/opt/My App/run",
                "--name=My App",
                "--icon",
                "myapp",
                "a \"b\"",
                "100%"
            ]
        );
        assert_eq!(command_line("gimp %f", "GIMP", None, ""), ["gimp"]);
    }
}
