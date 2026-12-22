//! The app launcher's rules: what it lists, how a query matches and ranks it, which entries are
//! favorites, how often each was launched, and the alias and shortcut the user gave it. The index
//! itself is read by `src/launcher`.

pub mod actions;
pub mod bindings;
pub mod cache;
pub mod desktop;
pub mod favorites;
pub mod files;
pub mod frecency;
pub mod icon_theme;
pub mod list;
pub mod matcher;
pub mod mime;
pub mod running;
pub mod thumbnailer;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// What a row opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    /// An app from the Start menu or a packaged app, opened through the shell.
    App,
    /// One of breve's own commands, by its `--do` name.
    Command,
    /// A page of the launcher's own, such as the emoji picker, which the launcher turns to.
    Page,
    /// A file or folder that file search found, opened as a double-click would.
    File,
}

impl Kind {
    /// What the row says it is, and what Enter does with it.
    pub fn label(self) -> &'static str {
        match self {
            Kind::App => "Application",
            Kind::Command | Kind::Page => "Command",
            Kind::File => "File",
        }
    }
}

/// How to open an app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Launch {
    Normal,
    /// As administrator, where the system can elevate.
    Elevated,
    /// Its quick action at this place in its entry's `quick`.
    Quick(usize),
}

/// One thing the launcher can open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Stable across runs, and the saved name for favorites and frecency: an app's shell parsing
    /// name (an AppUserModelID or a path), `breve:<command>` for a command, or `file:<path>`.
    pub id: String,
    /// What the row shows and the query matches.
    pub name: String,
    pub kind: Kind,
    /// The file a shortcut points at, when there is one: for Run as administrator, Open file
    /// location and Copy path. The file itself, for one. None for packaged apps and commands.
    pub path: Option<PathBuf>,
    /// The names of the app's quick actions (a desktop entry's actions, such as New Private
    /// Window), offered in its actions panel. Empty for the rest.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quick: Vec<String>,
}
