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

//! Reads and writes the stack file of a worktree, which names the parent of its branch, and works out what the worktree needs next in its stack.

use std::fs;
use std::path::Path;

use jam_factory_store::git::GitMode;
use serde::{Deserialize, Serialize};

use super::notes::{NOTES_FOLDER, write_file};
use super::prs::Runner;
use super::repos::{Repo, Worktree};

/// The stack file in the `.jam-factory` folder of a worktree.
const STACK_FILE: &str = "stack.json";

/// The place of a worktree's branch in its stack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stack {
    /// The branch this branch starts from.
    pub parent: String,
    /// The full sha of the parent's commit this branch starts from.
    pub fork: String,
    /// The full sha of the commit the child worktrees rebase onto, or `None` before the first sync.
    #[serde(rename = "syncPoint", default, skip_serializing_if = "Option::is_none")]
    pub sync_point: Option<String>,
}

/// What a worktree needs next in its stack, the most urgent first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum StackState {
    /// The branch must rebase: its parent has a new sync point or no longer exists.
    Rebase,
    /// The branch was rewritten after its last sync and must sync again.
    Rewritten,
    /// The parent was rewritten after its last sync and must sync first.
    Waits,
    /// The branch has commits its child worktrees cannot rebase onto yet.
    Ahead,
    /// Nothing to do.
    InStep,
}

/// The stack state of a worktree, with the number of commits to rebase onto or to sync.
#[derive(Debug, PartialEq, Serialize)]
pub struct StackStats {
    pub state: StackState,
    pub commits: u64,
}

impl StackStats {
    fn new(state: StackState, commits: u64) -> StackStats {
        StackStats { state, commits }
    }
}

/// Runs git in the main checkout `dir`.
struct Git<'a> {
    dir: &'a Path,
    runner: &'a dyn Runner,
}

impl Git<'_> {
    fn run(&self, args: &[&str]) -> Result<String, String> {
        self.runner.git(self.dir, GitMode::Safe, args)
    }

    /// Whether the history of `tip` holds `commit`.
    fn holds(&self, tip: &str, commit: &str) -> bool {
        self.run(&["merge-base", "--is-ancestor", commit, tip])
            .is_ok()
    }

    /// The number of commits `tip` has and `known` lack, or 0 when git fails.
    fn count(&self, tip: &str, known: &[&str]) -> u64 {
        let args = [&["rev-list", "--count", tip, "--not"], known].concat();

        self.run(&args)
            .ok()
            .and_then(|count| count.trim().parse().ok())
            .unwrap_or(0)
    }
}

/// Writes `stack` to the stack file of the worktree `folder`.
pub fn write_stack(folder: &Path, stack: &Stack) -> Result<(), String> {
    let json = serde_json::to_string_pretty(stack).map_err(|error| error.to_string())?;

    write_file(folder, STACK_FILE, &format!("{json}\n"))
}

/// The stack file of the worktree `folder`, or `None` without a readable one.
pub fn read_stack(folder: &Path) -> Option<Stack> {
    let text = fs::read_to_string(folder.join(NOTES_FOLDER).join(STACK_FILE)).ok()?;
    let stack: Stack = serde_json::from_str(&text).ok()?;

    is_sha(&stack.fork).then(|| Stack {
        sync_point: stack.sync_point.filter(|sha| is_sha(sha)),
        ..stack
    })
}

fn is_sha(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The parent of `worktree`, or `None` when it is the branch of the main checkout `main`.
pub fn stacked_parent<'a>(main: &Repo, worktree: &'a Worktree) -> Option<&'a str> {
    worktree
        .parent
        .as_deref()
        .filter(|parent| main.branch.as_deref() != Some(*parent))
}

/// The stack state of `worktree` of `main`, or `None` when it has no parent worktree and no child worktree.
pub fn stack_stats(main: &Repo, worktree: &Worktree, runner: &dyn Runner) -> Option<StackStats> {
    let branch = worktree.branch.as_deref()?;
    let stack = read_stack(Path::new(&worktree.path));
    let git = Git {
        dir: Path::new(&main.path),
        runner,
    };

    let as_child = stacked_parent(main, worktree)
        .zip(stack.as_ref())
        .and_then(|(parent, stack)| child_stats(main, parent, &stack.fork, &git));

    let sync_point = stack.and_then(|stack| stack.sync_point);
    let as_parent = parent_stats(main, branch, sync_point.as_deref(), &git);

    [as_child, as_parent]
        .into_iter()
        .flatten()
        .min_by_key(|stats| stats.state)
}

/// The state of a branch that starts from the commit `fork` of `parent`, or `None` when `parent` is a branch without a worktree.
fn child_stats(main: &Repo, parent: &str, fork: &str, git: &Git) -> Option<StackStats> {
    let tip = format!("refs/heads/{parent}");

    let worktree = main
        .worktrees
        .iter()
        .find(|worktree| worktree.branch.as_deref() == Some(parent));

    let Some(worktree) = worktree else {
        let gone = git
            .run(&["rev-parse", "--verify", "--quiet", &tip])
            .is_err();

        return gone.then(|| StackStats::new(StackState::Rebase, 0));
    };

    let target = read_stack(Path::new(&worktree.path)).and_then(|stack| stack.sync_point);

    let Some(target) = target else {
        return Some(StackStats::new(StackState::InStep, 0));
    };

    if !git.holds(&tip, &target) {
        return Some(StackStats::new(StackState::Waits, 0));
    }

    if fork == target || (git.holds(fork, &target) && git.holds(&tip, fork)) {
        return Some(StackStats::new(StackState::InStep, 0));
    }

    Some(StackStats::new(
        StackState::Rebase,
        git.count(&target, &[fork]),
    ))
}

/// The state of `branch` with the sync point `sync_point`, or `None` without a child worktree.
/// Before the first sync, it counts the commits that no child starts from.
fn parent_stats(
    main: &Repo,
    branch: &str,
    sync_point: Option<&str>,
    git: &Git,
) -> Option<StackStats> {
    let forks: Vec<String> = main
        .worktrees
        .iter()
        .filter(|worktree| worktree.parent.as_deref() == Some(branch))
        .filter_map(|worktree| read_stack(Path::new(&worktree.path)))
        .map(|stack| stack.fork)
        .collect();

    if forks.is_empty() {
        return None;
    }

    let tip = format!("refs/heads/{branch}");

    let commits = match sync_point {
        Some(sync_point) if !git.holds(&tip, sync_point) => {
            return Some(StackStats::new(StackState::Rewritten, 0));
        }
        Some(sync_point) => git.count(&tip, &[sync_point]),
        None => {
            let forks: Vec<&str> = forks.iter().map(String::as_str).collect();

            git.count(&tip, &forks)
        }
    };

    let state = if commits > 0 {
        StackState::Ahead
    } else {
        StackState::InStep
    };

    Some(StackStats::new(state, commits))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stack_file_holds_the_parent_and_the_fork() {
        let dir = tempfile::tempdir().unwrap();
        let stack = Stack {
            parent: "octonato/feature-1.a".to_string(),
            fork: "91bd3aa".to_string(),
            sync_point: None,
        };

        write_stack(dir.path(), &stack).unwrap();

        let folder = dir.path().join(".jam-factory");

        assert_eq!(
            fs::read_to_string(folder.join("stack.json")).unwrap(),
            "{\n  \"parent\": \"octonato/feature-1.a\",\n  \"fork\": \"91bd3aa\"\n}\n"
        );
        assert_eq!(
            fs::read_to_string(folder.join(".gitignore")).unwrap(),
            "*\n"
        );
        assert_eq!(read_stack(dir.path()), Some(stack));
    }

    #[test]
    fn a_stack_file_gives_its_sync_point_and_ignores_values_that_are_no_sha() {
        let dir = tempfile::tempdir().unwrap();
        let read = |text: &str| {
            write_file(dir.path(), STACK_FILE, text).unwrap();

            read_stack(dir.path())
        };
        let stack = |sync_point: Option<&str>| {
            Some(Stack {
                parent: "a".to_string(),
                fork: "91bd3aa".to_string(),
                sync_point: sync_point.map(str::to_string),
            })
        };

        assert_eq!(read_stack(dir.path()), None);
        assert_eq!(
            read(r#"{ "parent": "a", "fork": "91bd3aa", "syncPoint": "07c1f2e" }"#),
            stack(Some("07c1f2e"))
        );
        assert_eq!(
            read(r#"{ "parent": "a", "fork": "91bd3aa", "syncPoint": "--all" }"#),
            stack(None)
        );
        assert_eq!(read(r#"{ "parent": "a", "fork": "--all" }"#), None);
        assert_eq!(read("{"), None);
    }
}
