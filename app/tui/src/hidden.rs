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

//! The hidden worktrees of the TUI, and the file that keeps them.

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The file of the hidden worktrees, relative to the home folder.
const FILE: &str = ".jam-factory/tui-hidden.json";

/// The paths of the hidden worktrees, and whether the panes show them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hidden {
    paths: BTreeSet<String>,
    shown: bool,
}

/// The content of the file of the hidden worktrees.
#[derive(Debug, Serialize, Deserialize, Default)]
struct HiddenFile {
    #[serde(default)]
    worktrees: BTreeSet<String>,
}

impl Hidden {
    /// The hidden worktrees `paths`, not shown.
    pub fn new(paths: impl IntoIterator<Item = String>) -> Hidden {
        Hidden {
            paths: paths.into_iter().collect(),
            shown: false,
        }
    }

    /// Whether the worktree `path` is hidden.
    pub fn contains(&self, path: &str) -> bool {
        self.paths.contains(path)
    }

    /// Whether the panes leave out the worktree `path`.
    pub fn hides(&self, path: &str) -> bool {
        !self.shown && self.contains(path)
    }

    /// Whether the panes show the hidden worktrees.
    pub fn shown(&self) -> bool {
        self.shown
    }

    /// Hides the worktree `path`, or unhides it when it is hidden.
    pub fn toggle(&mut self, path: &str) {
        if !self.paths.remove(path) {
            self.paths.insert(path.to_string());
        }
    }

    /// Shows the hidden worktrees, or stops showing them.
    pub fn toggle_shown(&mut self) {
        self.shown = !self.shown;
    }

    /// The paths of the hidden worktrees.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.paths.iter().map(String::as_str)
    }
}

/// The path of the file of the hidden worktrees in the home folder `home`.
pub fn file(home: &Path) -> PathBuf {
    home.join(FILE)
}

/// The hidden worktrees in `file`. A missing file holds none.
pub fn load(file: &Path) -> Result<Hidden, String> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Hidden::default()),
        Err(error) => return Err(format!("Cannot read {}: {error}", file.display())),
    };

    let content: HiddenFile = serde_json::from_str(&text)
        .map_err(|error| format!("Cannot parse {}: {error}", file.display()))?;

    Ok(Hidden::new(content.worktrees))
}

/// Writes the paths of `hidden` that still exist on disk to `file`.
pub fn save(file: &Path, hidden: &Hidden) -> Result<(), String> {
    let content = HiddenFile {
        worktrees: hidden
            .paths()
            .filter(|path| Path::new(path).exists())
            .map(str::to_string)
            .collect(),
    };

    let text = serde_json::to_string_pretty(&content).map_err(|error| error.to_string())?;

    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)
            .map_err(|error| format!("Cannot create {}: {error}", folder.display()))?;
    }

    fs::write(file, text + "\n")
        .map_err(|error| format!("Cannot write {}: {error}", file.display()))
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
    fn save_keeps_the_existing_worktrees_and_load_reads_them() {
        let home = tempfile::tempdir().unwrap();
        let worktree = home.path().join("w");
        fs::create_dir(&worktree).unwrap();

        let path = worktree.to_string_lossy().to_string();
        let gone = home.path().join("gone").to_string_lossy().to_string();
        let hidden = Hidden::new([path.clone(), gone]);

        save(&file(home.path()), &hidden).unwrap();

        assert_eq!(load(&file(home.path())), Ok(Hidden::new([path])));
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
