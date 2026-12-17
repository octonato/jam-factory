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

//! Reads the states of the agentic sessions from the agent state files of the worktrees.

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::Deserialize;

/// The folder of the agent state files, relative to a worktree.
const FOLDER: &str = ".jam-factory/agents";

/// The state of an agentic session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentState {
    Idle,
    Working,
    Done,
    Blocked,
}

/// The content of an agent state file.
#[derive(Deserialize)]
struct StateFile {
    state: String,
    started: String,
}

/// The session states of each of `worktrees`, keyed by its path. A worktree without sessions is absent.
pub fn agent_states(worktrees: &[String]) -> HashMap<String, Vec<AgentState>> {
    worktrees
        .iter()
        .filter_map(|worktree| {
            let states = sessions(Path::new(worktree));

            (!states.is_empty()).then(|| (worktree.clone(), states))
        })
        .collect()
}

/// Deletes the agent state files of `worktree` and gives how many it deleted.
pub fn clear(worktree: &Path) -> Result<usize, String> {
    let folder = worktree.join(FOLDER);

    let entries = match fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(format!("Cannot read {}: {error}", folder.display())),
    };

    let mut cleared = 0;

    for path in entries.flatten().map(|entry| entry.path()) {
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }

        fs::remove_file(&path)
            .map_err(|error| format!("Cannot delete {}: {error}", path.display()))?;
        cleared += 1;
    }

    Ok(cleared)
}

/// The session states of `worktree`, ordered by start time, then by file name.
fn sessions(worktree: &Path) -> Vec<AgentState> {
    let Ok(entries) = fs::read_dir(worktree.join(FOLDER)) else {
        return Vec::new();
    };

    let mut sessions: Vec<(String, String, AgentState)> = entries
        .flatten()
        .filter_map(|entry| session(&entry.path()))
        .collect();

    sessions.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));

    sessions.into_iter().map(|(_, _, state)| state).collect()
}

/// The start time, file name and state of the agent state file at `path`, or `None` for a bad file.
fn session(path: &Path) -> Option<(String, String, AgentState)> {
    if path.extension()? != "json" {
        return None;
    }

    let name = path.file_name()?.to_string_lossy().into_owned();
    let text = fs::read_to_string(path).ok()?;
    let file: StateFile = serde_json::from_str(&text).ok()?;

    Some((file.started, name, state(&file.state)?))
}

/// The agent state of the state text `text`, or `None` for an unknown state.
fn state(text: &str) -> Option<AgentState> {
    match text {
        "idle" => Some(AgentState::Idle),
        "working" => Some(AgentState::Working),
        "done" => Some(AgentState::Done),
        "blocked" => Some(AgentState::Blocked),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tempfile::TempDir;

    use super::*;

    /// An empty worktree folder with a space in its path.
    fn worktree() -> TempDir {
        tempfile::Builder::new()
            .prefix("my worktree")
            .tempdir()
            .unwrap()
    }

    /// The path of `worktree`.
    fn path(worktree: &TempDir) -> String {
        worktree.path().to_string_lossy().into_owned()
    }

    /// Writes `content` to the file `name` in the agent state folder of `worktree`.
    fn write(worktree: &TempDir, name: &str, content: &str) {
        let folder = worktree.path().join(FOLDER);

        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(name), content).unwrap();
    }

    /// Writes the agent state file `name` of `worktree` with `state`, started at `started`.
    fn write_state(worktree: &TempDir, name: &str, state: &str, started: &str) {
        let content = json!({ "state": state, "started": started, "updated": started });

        write(worktree, name, &content.to_string());
    }

    #[test]
    fn a_missing_folder_has_no_sessions() {
        let worktree = worktree();

        assert_eq!(agent_states(&[path(&worktree)]), HashMap::new());
    }

    #[test]
    fn sessions_are_ordered_by_started_then_by_name() {
        let worktree = worktree();

        write_state(&worktree, "b.json", "working", "2026-12-12T10:00:00Z");
        write_state(&worktree, "a.json", "done", "2026-12-12T10:00:00Z");
        write_state(&worktree, "c.json", "blocked", "2026-12-12T09:00:00Z");

        assert_eq!(
            agent_states(&[path(&worktree)]),
            HashMap::from([(
                path(&worktree),
                vec![AgentState::Blocked, AgentState::Done, AgentState::Working]
            )])
        );
    }

    #[test]
    fn bad_files_are_skipped() {
        let worktree = worktree();

        write(&worktree, "bad.json", "not json");
        write_state(&worktree, "odd.json", "paused", "2026-12-12T09:00:00Z");
        write_state(&worktree, "ok.json", "idle", "2026-12-12T10:00:00Z");
        write_state(&worktree, "notes.txt", "idle", "2026-12-12T08:00:00Z");

        assert_eq!(
            agent_states(&[path(&worktree)]),
            HashMap::from([(path(&worktree), vec![AgentState::Idle])])
        );
    }

    #[test]
    fn seven_sessions_are_all_returned() {
        let worktree = worktree();

        let states = [
            ("done", AgentState::Done),
            ("blocked", AgentState::Blocked),
            ("idle", AgentState::Idle),
            ("working", AgentState::Working),
            ("idle", AgentState::Idle),
            ("blocked", AgentState::Blocked),
            ("done", AgentState::Done),
        ];

        for (index, (state, _)) in states.iter().enumerate() {
            let started = format!("2026-12-12T10:00:0{index}Z");

            write_state(&worktree, &format!("s{index}.json"), state, &started);
        }

        let expected: Vec<AgentState> = states.iter().map(|(_, state)| *state).collect();

        assert_eq!(
            agent_states(&[path(&worktree)]),
            HashMap::from([(path(&worktree), expected)])
        );
    }

    #[test]
    fn clear_deletes_only_the_state_files() {
        let worktree = worktree();

        write_state(&worktree, "a.json", "working", "2026-12-12T10:00:00Z");
        write(&worktree, "bad.json", "not json");
        write(&worktree, "notes.txt", "keep");

        assert_eq!(clear(worktree.path()), Ok(2));
        assert_eq!(agent_states(&[path(&worktree)]), HashMap::new());
        assert!(worktree.path().join(FOLDER).join("notes.txt").exists());
    }

    #[test]
    fn clear_without_a_folder_deletes_nothing() {
        let worktree = worktree();

        assert_eq!(clear(worktree.path()), Ok(0));
    }

    #[test]
    fn each_worktree_gets_its_own_sessions() {
        let first = worktree();
        let second = worktree();

        write_state(&first, "a.json", "working", "2026-12-12T10:00:00Z");
        write_state(&second, "b.json", "done", "2026-12-12T10:00:00Z");

        assert_eq!(
            agent_states(&[path(&first), path(&second)]),
            HashMap::from([
                (path(&first), vec![AgentState::Working]),
                (path(&second), vec![AgentState::Done]),
            ])
        );
    }
}
