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

//! The replies of the `jam-factory-server` API that the TUI reads.

use serde::Deserialize;

/// The reply of `GET /api/repos`: the main checkouts in config order, or the config error.
#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct ReposReply {
    pub error: Option<String>,
    pub repos: Vec<Repo>,
}

/// A main checkout with its linked worktrees, or with the reason they cannot be listed.
#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct Repo {
    pub org: String,
    pub repo: String,
    pub path: String,
    /// The name the config gives the repo.
    #[serde(default)]
    pub name: Option<String>,
    pub error: Option<String>,
    pub worktrees: Vec<Worktree>,
}

impl Repo {
    /// This repo without its worktrees in temp folders.
    pub fn without_temp_worktrees(mut self) -> Repo {
        self.worktrees
            .retain(|worktree| !is_temp_worktree(&worktree.path));

        self
    }
}

/// A linked worktree with its branch, or with its short sha when its HEAD is detached.
#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct Worktree {
    pub path: String,
    pub branch: Option<String>,
    pub head: Option<String>,
}

/// The path prefixes of the temp folders that hold agent worktrees.
const TEMP_FOLDERS: [&str; 4] = [
    "/tmp/",
    "/private/tmp/",
    "/var/folders/",
    "/private/var/folders/",
];

/// Returns true when `path` starts with one of `TEMP_FOLDERS`.
pub fn is_temp_worktree(path: &str) -> bool {
    TEMP_FOLDERS.iter().any(|folder| path.starts_with(folder))
}

/// The reply of `GET /api/prs` and `GET /api/prs/cached`, with `prs: None` before the first listing.
#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct PrsReply {
    pub error: Option<String>,
    pub prs: Option<Vec<Pr>>,
}

/// An open PR.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Pr {
    pub number: u64,
    pub title: String,
    pub author: String,
    pub branch: String,
    pub draft: bool,
    pub ci: Ci,
    pub review: Review,
    pub additions: u64,
    pub deletions: u64,
    /// Whether the PR has an open review request.
    #[serde(default)]
    pub review_requested: bool,
}

/// The combined state of the checks of a PR.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Ci {
    None,
    Passing,
    Pending,
    Failing,
}

/// The review state of a PR.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Review {
    None,
    Commented,
    ReviewRequired,
    Approved,
    ChangesRequested,
}

/// The reply of `GET /api/worktrees/stats`: the stats of the linked worktrees of a main checkout.
#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct StatsReply {
    pub worktrees: Vec<WorktreeStats>,
}

/// The title and the line counts of a linked worktree since its fork point, and whether its work is merged.
#[derive(Deserialize, Debug, Clone, PartialEq, Default)]
pub struct WorktreeStats {
    pub path: String,
    /// The subject of the first commit since the fork point.
    pub title: Option<String>,
    pub additions: Option<u64>,
    pub deletions: Option<u64>,
    #[serde(default)]
    pub merged: bool,
}

/// The reply of `GET /api/repos/github`: the GitHub name and the version of a main checkout.
#[derive(Deserialize, Debug, Clone, PartialEq, Default)]
pub struct RepoGithub {
    pub name: Option<String>,
    /// The latest release tag, else the newest tag.
    pub version: Option<String>,
}

/// The reply of `POST /api/prs/checkout` and `POST /api/worktrees`: the path of the worktree.
#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct PathReply {
    pub path: String,
}

/// The reply of `GET /api/notifications`: the action marks of the reviewed PRs and of my own PRs.
#[derive(Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Marks {
    #[serde(default)]
    pub notifications: Vec<Mark>,
    #[serde(default)]
    pub own: Vec<Mark>,
}

/// The action mark of the PR `number` of the main checkout `repo`, held in `worktree`.
#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct Mark {
    pub repo: String,
    pub number: u64,
    pub worktree: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A linked worktree at `path` on the branch `f`.
    fn worktree(path: &str) -> Worktree {
        Worktree {
            path: path.to_string(),
            branch: Some("f".to_string()),
            head: None,
        }
    }

    #[test]
    fn a_worktree_in_a_temp_folder_is_a_temp_worktree() {
        for path in [
            "/tmp/agent/r",
            "/private/tmp/agent/r",
            "/var/folders/xy/T/agent/r",
            "/private/var/folders/xy/T/agent/r",
        ] {
            assert!(is_temp_worktree(path), "{path}");
        }

        for path in ["/s/o/r/f", "/tmpfoo/r", "/home/me/tmp/r", "/var/lib/r"] {
            assert!(!is_temp_worktree(path), "{path}");
        }
    }

    #[test]
    fn without_temp_worktrees_keeps_the_other_worktrees() {
        let repo = Repo {
            org: "o".to_string(),
            repo: "r".to_string(),
            path: "/s/o/r/main".to_string(),
            name: None,
            error: None,
            worktrees: vec![worktree("/s/o/r/f"), worktree("/tmp/agent/r")],
        };

        assert_eq!(
            repo.without_temp_worktrees().worktrees,
            vec![worktree("/s/o/r/f")]
        );
    }
}
