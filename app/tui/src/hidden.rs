// Copyright 2026 Renato Cavalcanti
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! The hidden worktrees and repos of the TUI, and the file that keeps them.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

pub use jam_board_core::hidden::file;
use jam_board_core::hidden::{HiddenFile, read};

/// The hidden worktrees and repos, and whether the panes show them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hidden {
    /// The paths of the hidden worktrees.
    worktrees: BTreeSet<String>,
    /// The main checkout paths of the hidden repos.
    repos: BTreeSet<String>,
    shown: bool,
}

impl Hidden {
    /// The hidden `worktrees` and no hidden repo, not shown.
    pub fn new(worktrees: impl IntoIterator<Item = String>) -> Hidden {
        Hidden {
            worktrees: worktrees.into_iter().collect(),
            ..Hidden::default()
        }
    }

    /// These hidden worktrees, with the repos of the main checkouts `mains` as the hidden repos.
    pub fn with_repos(self, mains: impl IntoIterator<Item = String>) -> Hidden {
        Hidden {
            repos: mains.into_iter().collect(),
            ..self
        }
    }

    /// Whether the worktree `path` is hidden.
    pub fn contains(&self, path: &str) -> bool {
        self.worktrees.contains(path)
    }

    /// Whether the repo of the main checkout `main` is hidden.
    pub fn contains_repo(&self, main: &str) -> bool {
        self.repos.contains(main)
    }

    /// Whether the panes leave out the worktree `path`.
    pub fn hides(&self, path: &str) -> bool {
        !self.shown && self.contains(path)
    }

    /// Whether the Repos pane leaves out the repo of the main checkout `main`.
    pub fn hides_repo(&self, main: &str) -> bool {
        !self.shown && self.contains_repo(main)
    }

    /// Whether the panes show the hidden worktrees and repos.
    pub fn shown(&self) -> bool {
        self.shown
    }

    /// Hides the worktree `path`, or unhides it when it is hidden.
    pub fn toggle(&mut self, path: &str) {
        toggle(&mut self.worktrees, path);
    }

    /// Hides the repo of the main checkout `main`, or unhides it when it is hidden.
    pub fn toggle_repo(&mut self, main: &str) {
        toggle(&mut self.repos, main);
    }

    /// Shows the hidden worktrees and repos, or stops showing them.
    pub fn toggle_shown(&mut self) {
        self.shown = !self.shown;
    }
}

/// Removes `path` from `paths`, or adds it when it is missing.
fn toggle(paths: &mut BTreeSet<String>, path: &str) {
    if !paths.remove(path) {
        paths.insert(path.to_string());
    }
}

/// The hidden worktrees and repos in `file`. A missing file holds none.
pub fn load(file: &Path) -> Result<Hidden, String> {
    let content = read(file)?;

    Ok(Hidden::new(content.worktrees).with_repos(content.repos))
}

/// Writes the paths of `hidden` that still exist on disk to `file`.
pub fn save(file: &Path, hidden: &Hidden) -> Result<(), String> {
    let content = HiddenFile {
        worktrees: existing(&hidden.worktrees),
        repos: existing(&hidden.repos),
    };

    let text = serde_json::to_string_pretty(&content).map_err(|error| error.to_string())?;

    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)
            .map_err(|error| format!("Cannot create {}: {error}", folder.display()))?;
    }

    fs::write(file, text + "\n")
        .map_err(|error| format!("Cannot write {}: {error}", file.display()))
}

/// The `paths` that exist on disk.
fn existing(paths: &BTreeSet<String>) -> BTreeSet<String> {
    paths
        .iter()
        .filter(|path| Path::new(path).exists())
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_hides_and_unhides() {
        let mut hidden = Hidden::default();

        hidden.toggle("/w/a");

        assert!(hidden.contains("/w/a"));
        assert!(hidden.hides("/w/a"));

        hidden.toggle("/w/a");

        assert!(!hidden.contains("/w/a"));
        assert!(!hidden.hides("/w/a"));
    }

    #[test]
    fn toggle_repo_hides_and_unhides_only_the_repo() {
        let mut hidden = Hidden::default();

        hidden.toggle_repo("/m");

        assert!(hidden.contains_repo("/m"));
        assert!(hidden.hides_repo("/m"));
        assert!(!hidden.contains("/m"));

        hidden.toggle_shown();

        assert!(hidden.contains_repo("/m"));
        assert!(!hidden.hides_repo("/m"));

        hidden.toggle_repo("/m");

        assert!(!hidden.contains_repo("/m"));
    }

    #[test]
    fn shown_hidden_worktrees_are_not_left_out() {
        let mut hidden = Hidden::new(["/w/a".to_string()]);

        hidden.toggle_shown();

        assert!(hidden.shown());
        assert!(hidden.contains("/w/a"));
        assert!(!hidden.hides("/w/a"));

        hidden.toggle_shown();

        assert!(hidden.hides("/w/a"));
    }

    #[test]
    fn a_missing_file_holds_no_hidden_worktree() {
        let home = tempfile::tempdir().unwrap();

        assert_eq!(load(&file(home.path())), Ok(Hidden::default()));
    }

    #[test]
    fn save_keeps_the_existing_paths_and_load_reads_them() {
        let home = tempfile::tempdir().unwrap();
        let worktree = home.path().join("w");
        fs::create_dir(&worktree).unwrap();

        let path = worktree.to_string_lossy().to_string();
        let gone = home.path().join("gone").to_string_lossy().to_string();
        let hidden = Hidden::new([path.clone(), gone.clone()]).with_repos([path.clone(), gone]);

        save(&file(home.path()), &hidden).unwrap();

        assert_eq!(
            load(&file(home.path())),
            Ok(Hidden::new([path.clone()]).with_repos([path]))
        );
    }

    #[test]
    fn a_broken_file_is_an_error() {
        let home = tempfile::tempdir().unwrap();
        let file = file(home.path());
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "not json").unwrap();

        let error = load(&file).unwrap_err();

        assert!(error.contains("Cannot parse"), "{error}");
    }
}
