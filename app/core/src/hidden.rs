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

//! The file that keeps the worktrees and repos hidden in Jam Board.

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The file, relative to the home folder.
const FILE: &str = ".jam-factory/tui-hidden.json";

/// The content of the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct HiddenFile {
    /// The paths of the hidden worktrees.
    #[serde(default)]
    pub worktrees: BTreeSet<String>,
    /// The main checkout paths of the hidden repos.
    #[serde(default)]
    pub repos: BTreeSet<String>,
}

/// The path of the file in the home folder `home`.
pub fn file(home: &Path) -> PathBuf {
    home.join(FILE)
}

/// The content of `file`, empty when the file is missing.
pub fn read(file: &Path) -> Result<HiddenFile, String> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(HiddenFile::default()),
        Err(error) => return Err(format!("Cannot read {}: {error}", file.display())),
    };

    serde_json::from_str(&text).map_err(|error| format!("Cannot parse {}: {error}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_without_repos_hides_only_its_worktrees() {
        let home = tempfile::tempdir().unwrap();
        let file = file(home.path());
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, r#"{"worktrees": ["/w/a"]}"#).unwrap();

        assert_eq!(
            read(&file),
            Ok(HiddenFile {
                worktrees: BTreeSet::from(["/w/a".to_string()]),
                repos: BTreeSet::new(),
            })
        );
    }
}
