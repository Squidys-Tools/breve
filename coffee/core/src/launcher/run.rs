//! What the launcher does with the row it is on.

use std::path::PathBuf;

use model::launcher::Launch;
use model::launcher::actions::{self, Action, Facts, Shortcut, primary};
use model::launcher::favorites::Favorites;

use super::{Keep, Launcher};
use crate::panel::Panel;
use crate::{Ask, Turn};

impl Launcher {
    pub(super) fn enter(&mut self, turn: &mut Turn) -> Option<String> {
        let Some(panel) = &self.panel else {
            let action = match self.entry(self.selected) {
                Some(entry) => primary(entry.kind),
                None if self.is_answer(self.selected) => Action::CopyAnswer,
                None => return None,
            };
            return self.run(action, turn);
        };
        if self.naming {
            let alias = panel.search.trim().to_owned();
            self.panel = None;
            self.name(&alias, turn);
            return None;
        }
        let action = self.actions(&panel.search).get(panel.lit).copied()?;
        self.run(action, turn)
    }

    pub(super) fn run(&mut self, action: Action, turn: &mut Turn) -> Option<String> {
        self.panel = None;
        let path = self
            .entry(self.selected)
            .and_then(|entry| entry.path.clone());
        match action {
            Action::OpenApplication => self.launch(Launch::Normal, turn),
            Action::Quick(at) => self.launch(Launch::Quick(at), turn),
            Action::RunAsAdministrator => self.launch(Launch::Elevated, turn),
            Action::RunCommand | Action::OpenPage => return self.opened(turn),
            Action::OpenFile => {
                self.opened(turn);
                turn.asks.extend(path.map(Ask::OpenPath));
            }
            Action::OpenFileLocation => self.with_path(path, Ask::ShowInFolder, turn),
            Action::CopyFile => self.with_path(path, |path| Ask::CopyFiles(vec![path]), turn),
            Action::CopyPath => {
                let copy = |path: PathBuf| Ask::CopyText(path.display().to_string());
                self.with_path(path, copy, turn);
            }
            Action::AddFavorite | Action::RemoveFavorite => {
                let toggle = |favorites: &mut Favorites, id: &str| {
                    favorites.toggle(id);
                };
                self.favor(toggle, turn);
            }
            Action::MoveUpFavorite => self.favor(|all, id| all.move_by(id, -1), turn),
            Action::MoveDownFavorite => self.favor(|all, id| all.move_by(id, 1), turn),
            Action::SetAlias => {
                let alias = self
                    .entry(self.selected)
                    .and_then(|entry| self.bindings.alias(&entry.id));
                let search = alias.unwrap_or_default().to_owned();
                self.panel = Some(Panel { search, lit: 0 });
                self.naming = true;
            }
            Action::RemoveAlias => self.name("", turn),
            Action::CopyAnswer => {
                turn.asks.extend(
                    self.answer
                        .as_ref()
                        .map(|answer| Ask::CopyText(answer.value.clone())),
                );
                self.close(turn);
            }
            Action::CopyQuestion => {
                turn.asks.push(Ask::CopyText(self.query.trim().to_owned()));
                self.close(turn);
            }
            Action::PutAnswerInSearch => {
                if let Some(answer) = self.answer.take() {
                    self.type_in(answer.value, turn);
                }
            }
            Action::SwapUnits => {
                if let Some(swapped) = self.swapped() {
                    self.type_in(swapped, turn);
                }
            }
            // Of pages and of shortcuts, which the launcher has none of yet.
            Action::PreviewFile
            | Action::LeaveFolderOut
            | Action::SetShortcut
            | Action::RemoveShortcut
            | Action::ShowHistory => {}
        }
        None
    }

    pub(super) fn launch(&mut self, how: Launch, turn: &mut Turn) {
        if let Some(id) = self.opened(turn) {
            turn.asks.push(Ask::Launch(id, how));
        }
    }

    /// The chosen row is being opened: remember that, put the launcher away, and say what it was.
    pub(super) fn opened(&mut self, turn: &mut Turn) -> Option<String> {
        let id = self.entry(self.selected)?.id.clone();
        self.frecency.record(&id, turn.clock.seconds(turn.now));
        turn.asks
            .push(Ask::Keep(Keep::Frecency, self.frecency.to_json()));
        self.close(turn);
        Some(id)
    }

    pub(super) fn with_path(
        &mut self,
        path: Option<PathBuf>,
        ask: impl Fn(PathBuf) -> Ask,
        turn: &mut Turn,
    ) {
        if let Some(path) = path {
            turn.asks.push(ask(path));
            self.close(turn);
        }
    }

    pub(super) fn favor(&mut self, change: impl Fn(&mut Favorites, &str), turn: &mut Turn) {
        let Some(id) = self.entry(self.selected).map(|entry| entry.id.clone()) else {
            return;
        };
        change(&mut self.favorites, &id);
        turn.asks
            .push(Ask::Keep(Keep::Favorites, self.favorites.to_json()));
        self.list(self.held(), turn);
    }

    pub(super) fn name(&mut self, alias: &str, turn: &mut Turn) {
        let Some(entry) = self.entry(self.selected).cloned() else {
            return;
        };
        self.bindings.set_alias(&entry.id, &entry.name, alias);
        turn.asks
            .push(Ask::Keep(Keep::Bindings, self.bindings.to_json()));
        self.list(self.held(), turn);
    }

    pub(super) fn swapped(&self) -> Option<String> {
        (self.calculator.as_ref()?).swapped(&self.query, self.answer.as_ref()?)
    }

    /// What can be done with the chosen row, of what `search` leaves.
    pub fn actions(&self, search: &str) -> Vec<Action> {
        if self.is_answer(self.selected) {
            let history = |action: &Action| *action != Action::ShowHistory;
            return (actions::calculator(self.swapped().is_some(), search).into_iter())
                .filter(history)
                .collect();
        }
        let Some(entry) = self.entry(self.selected) else {
            return Vec::new();
        };
        let ids = self.favorites.ids();
        let place = ids.iter().position(|id| *id == entry.id);
        let facts = Facts {
            is_previewed: true,
            favorite: place.is_some(),
            first_favorite: place == Some(0),
            last_favorite: place.is_some_and(|at| at + 1 == ids.len()),
            can_elevate: false,
            has_alias: self.alias(entry).is_some(),
            shortcut: Shortcut::Unavailable,
        };
        (actions::matching(entry, facts, search).into_iter())
            .filter(|action| *action != Action::LeaveFolderOut)
            .collect()
    }
}
