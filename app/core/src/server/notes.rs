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

//! Writes the untracked files of a worktree in its `.jam-factory` folder.

use std::fs;
use std::path::Path;

/// The folder of a worktree that holds its untracked notes.
pub(super) const NOTES_FOLDER: &str = ".jam-factory";

/// The file in the notes folder that makes git ignore the folder.
const GITIGNORE: &str = ".gitignore";

/// The note of a worktree that holds the title and the link of its issue.
pub const ISSUE_NOTE: &str = "issue.md";

/// The note of a worktree that holds the title and the link of its pull request.
pub const PR_NOTE: &str = "pr.md";

/// Writes `title` and `url` to the note `name` of the worktree `folder`.
pub fn write_note(folder: &Path, name: &str, title: &str, url: &str) -> Result<(), String> {
    write_file(folder, name, &format!("# {title}\n\n{url}\n"))
}

/// Writes `text` to the file `name` in the notes folder of the worktree `folder`.
pub(super) fn write_file(folder: &Path, name: &str, text: &str) -> Result<(), String> {
    let notes = folder.join(NOTES_FOLDER);

    fs::create_dir_all(&notes).map_err(|error| error.to_string())?;
    ignore_folder(&notes)?;

    fs::write(notes.join(name), text).map_err(|error| error.to_string())
}

/// Writes `*` to the `.gitignore` of the notes folder `notes` when the file is missing.
fn ignore_folder(notes: &Path) -> Result<(), String> {
    let gitignore = notes.join(GITIGNORE);

    if gitignore.exists() {
        return Ok(());
    }

    fs::write(gitignore, "*\n").map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_holds_the_title_and_the_url() {
        let dir = tempfile::tempdir().unwrap();
        let url = "https://github.com/o/r/pull/12";

        write_note(dir.path(), PR_NOTE, "Fix it", url).unwrap();

        assert_eq!(
            fs::read_to_string(dir.path().join(".jam-factory/pr.md")).unwrap(),
            format!("# Fix it\n\n{url}\n")
        );
    }

    #[test]
    fn a_note_writes_the_gitignore_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let url = "https://github.com/o/r/pull/12";

        write_note(dir.path(), PR_NOTE, "Fix it", url).unwrap();

        assert_eq!(
            fs::read_to_string(dir.path().join(".jam-factory/.gitignore")).unwrap(),
            "*\n"
        );
    }

    #[test]
    fn a_note_keeps_an_existing_gitignore() {
        let dir = tempfile::tempdir().unwrap();
        let notes = dir.path().join(".jam-factory");
        let url = "https://github.com/o/r/issues/45";

        fs::create_dir_all(&notes).unwrap();
        fs::write(notes.join(".gitignore"), "state/\n").unwrap();

        write_note(dir.path(), ISSUE_NOTE, "Add X", url).unwrap();

        assert_eq!(
            fs::read_to_string(notes.join(".gitignore")).unwrap(),
            "state/\n"
        );
    }
}
