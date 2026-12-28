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

//! The latest pieces of the board received from the worker threads.

use std::collections::{HashMap, HashSet};

use crate::agents::AgentState;
use crate::board::{self, Board};
use crate::model::{Marks, Pr, Repo, RepoGithub, WorktreeStats};

/// A piece of the board received from a worker thread.
#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    Repos(Vec<Repo>),
    Prs {
        main: String,
        prs: Vec<Pr>,
    },
    Github {
        main: String,
        github: RepoGithub,
    },
    Marks(Marks),
    Rex(HashSet<String>),
    /// The agent states of each worktree, keyed by its path.
    Agents(HashMap<String, Vec<AgentState>>),
    Stats(WorktreeStats),
    /// The first error of a cache cycle, or `None` after a cycle without one.
    Error(Option<String>),
}

/// The latest pieces of the board and the worktree paths hidden after deletion.
#[derive(Default)]
pub struct Feed {
    repos: Option<Vec<Repo>>,
    prs: HashMap<String, Vec<Pr>>,
    github: HashMap<String, RepoGithub>,
    marks: Marks,
    rex: HashSet<String>,
    agents: HashMap<String, Vec<AgentState>>,
    stats: HashMap<String, WorktreeStats>,
    deleted: HashSet<String>,
}

impl Feed {
    /// Stores the latest piece of the board, ignoring cache cycle errors.
    pub fn apply(&mut self, update: Update) {
        match update {
            Update::Repos(repos) => {
                self.deleted.retain(|path| {
                    repos
                        .iter()
                        .any(|repo| repo.worktrees.iter().any(|worktree| &worktree.path == path))
                });
                self.repos = Some(repos);
            }
            Update::Prs { main, prs } => {
                self.prs.insert(main, prs);
            }
            Update::Github { main, mut github } => {
                if github.error.is_some()
                    && let Some(previous) = self.github.get(&main)
                {
                    github.name = github.name.or_else(|| previous.name.clone());
                    github.version = github.version.or_else(|| previous.version.clone());
                }

                self.github.insert(main, github);
            }
            Update::Marks(marks) => self.marks = marks,
            Update::Rex(rex) => self.rex = rex,
            Update::Agents(agents) => self.agents = agents,
            Update::Stats(stats) => {
                if !self.deleted.contains(&stats.path) {
                    self.stats.insert(stats.path.clone(), stats);
                }
            }
            Update::Error(_) => {}
        }
    }

    /// Drops the stats of `worktree` and hides its path until a repos reply omits it.
    pub fn forget(&mut self, worktree: &str) {
        self.stats.remove(worktree);
        self.deleted.insert(worktree.to_string());
    }

    /// The main checkout paths of the repos without an error, in config order.
    pub fn mains(&self) -> Vec<String> {
        self.repos
            .iter()
            .flatten()
            .filter(|repo| repo.error.is_none())
            .map(|repo| repo.path.clone())
            .collect()
    }

    /// Builds the board without deleted worktrees, or gives `None` before the first repos reply.
    pub fn board(&self, user: &str) -> Option<Board> {
        let mut repos = self.repos.clone()?;

        for repo in &mut repos {
            repo.worktrees
                .retain(|worktree| !self.deleted.contains(&worktree.path));
        }

        Some(board::build(
            &repos,
            &self.prs,
            &self.stats,
            &self.github,
            &self.marks,
            &self.rex,
            &self.agents,
            user,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Ci, Mark, Review, Worktree};

    const USER: &str = "me";

    fn repo(worktrees: &[&str]) -> Repo {
        Repo {
            org: "o".to_string(),
            repo: "r".to_string(),
            path: "/m".to_string(),
            github: "o/r".to_string(),
            name: None,
            error: None,
            worktrees: worktrees
                .iter()
                .map(|path| Worktree {
                    path: path.to_string(),
                    branch: Some(path.rsplit('/').next().unwrap().to_string()),
                    head: None,
                    parent: None,
                })
                .collect(),
        }
    }

    fn pr() -> Pr {
        Pr {
            number: 7,
            title: "A".to_string(),
            author: "alice".to_string(),
            branch: "a".to_string(),
            draft: false,
            ci: Ci::Passing,
            review: Review::Approved,
            additions: 3,
            deletions: 1,
            review_requested: false,
        }
    }

    fn stats() -> WorktreeStats {
        WorktreeStats {
            path: "/w/a".to_string(),
            title: Some("feat: a".to_string()),
            additions: Some(3),
            deletions: Some(1),
            merged: false,
            stack: None,
        }
    }

    fn marks() -> Marks {
        Marks {
            notifications: vec![Mark {
                repo: "/m".to_string(),
                number: 7,
                worktree: "/w/a".to_string(),
            }],
            own: Vec::new(),
            to_submit: Vec::new(),
            new_prs: Vec::new(),
        }
    }

    #[test]
    fn no_board_before_repos() {
        let mut feed = Feed::default();
        feed.apply(Update::Marks(marks()));
        feed.apply(Update::Rex(HashSet::new()));

        assert_eq!(feed.board(USER), None);
    }

    #[test]
    fn the_board_shows_from_repos_alone() {
        let mut feed = Feed::default();
        feed.apply(Update::Repos(vec![repo(&["/w/a"])]));

        let board = feed.board(USER).unwrap();

        assert_eq!(board.worktrees.len(), 1);
        assert_eq!(board.worktrees[0].worktree, "/w/a");
        assert_eq!(board.worktrees[0].pr, None);
        assert_eq!(board.worktrees[0].stats, None);
    }

    #[test]
    fn updates_in_any_order_build_the_same_board() {
        let mut first = Feed::default();
        let mut second = Feed::default();
        let repos = || Update::Repos(vec![repo(&["/w/a"])]);
        let prs = || Update::Prs {
            main: "/m".to_string(),
            prs: vec![pr()],
        };
        let github = || Update::Github {
            main: "/m".to_string(),
            github: RepoGithub {
                error: None,
                name: Some("Project".to_string()),
                version: Some("v2".to_string()),
            },
        };
        let rex = || Update::Rex(HashSet::from(["alice@o/r/a".to_string()]));

        for update in [
            repos(),
            prs(),
            Update::Stats(stats()),
            Update::Marks(marks()),
            github(),
            rex(),
        ] {
            first.apply(update);
        }

        for update in [
            Update::Stats(stats()),
            Update::Marks(marks()),
            rex(),
            github(),
            repos(),
            prs(),
        ] {
            second.apply(update);
        }

        let board = first.board(USER).unwrap();

        assert_eq!(Some(board.clone()), second.board(USER));
        assert_eq!(board.worktrees[0].pr, Some(pr()));
        assert_eq!(board.worktrees[0].stats, Some(stats()));
        assert!(board.worktrees[0].marked);
        assert!(board.worktrees[0].rex);
        assert_eq!(board.repos[0].name, "Project");
        assert_eq!(board.repos[0].version.as_deref(), Some("v2"));
    }

    #[test]
    fn agents_update_reaches_the_board() {
        let mut feed = Feed::default();
        feed.apply(Update::Repos(vec![repo(&["/w/a"])]));
        feed.apply(Update::Agents(HashMap::from([(
            "/w/a".to_string(),
            vec![AgentState::Working, AgentState::Done],
        )])));

        assert_eq!(
            feed.board(USER).unwrap().worktrees[0].agents,
            vec![AgentState::Working, AgentState::Done]
        );

        feed.apply(Update::Agents(HashMap::new()));

        assert!(feed.board(USER).unwrap().worktrees[0].agents.is_empty());
    }

    #[test]
    fn failed_github_updates_keep_previous_values_only_for_missing_fields() {
        let mut feed = Feed::default();
        feed.apply(Update::Repos(vec![repo(&[])]));
        feed.apply(Update::Github {
            main: "/m".to_string(),
            github: RepoGithub {
                error: None,
                name: Some("Project".to_string()),
                version: Some("v2".to_string()),
            },
        });

        for (name, version, expected_name, expected_version) in [
            (Some("Renamed"), None, "Renamed", "v2"),
            (None, Some("v3"), "Renamed", "v3"),
        ] {
            feed.apply(Update::Github {
                main: "/m".to_string(),
                github: RepoGithub {
                    error: Some("graphql down".to_string()),
                    name: name.map(str::to_string),
                    version: version.map(str::to_string),
                },
            });

            let board = feed.board(USER).unwrap();

            assert_eq!(board.repos[0].name, expected_name);
            assert_eq!(board.repos[0].version.as_deref(), Some(expected_version));
        }
    }

    #[test]
    fn successful_github_updates_clear_missing_values() {
        let mut feed = Feed::default();
        feed.apply(Update::Repos(vec![repo(&[])]));
        feed.apply(Update::Github {
            main: "/m".to_string(),
            github: RepoGithub {
                error: None,
                name: Some("Project".to_string()),
                version: Some("v2".to_string()),
            },
        });

        feed.apply(Update::Github {
            main: "/m".to_string(),
            github: RepoGithub::default(),
        });

        let board = feed.board(USER).unwrap();

        assert_eq!(board.repos[0].name, "r");
        assert_eq!(board.repos[0].version, None);
    }

    #[test]
    fn a_forgotten_worktree_stays_hidden_until_repos_drop_it() {
        let mut feed = Feed::default();
        feed.apply(Update::Repos(vec![repo(&["/w/a"])]));
        feed.apply(Update::Stats(stats()));
        feed.forget("/w/a");

        assert!(feed.board(USER).unwrap().worktrees.is_empty());
        assert_eq!(feed.board(USER).unwrap().repos[0].worktrees, 0);

        feed.apply(Update::Repos(vec![repo(&["/w/a"])]));

        assert!(feed.board(USER).unwrap().worktrees.is_empty());

        feed.apply(Update::Stats(stats()));

        assert!(feed.board(USER).unwrap().worktrees.is_empty());

        feed.apply(Update::Repos(vec![repo(&[])]));
        feed.apply(Update::Repos(vec![repo(&["/w/a"])]));

        let board = feed.board(USER).unwrap();

        assert_eq!(board.worktrees.len(), 1);
        assert_eq!(board.worktrees[0].worktree, "/w/a");
        assert_eq!(board.worktrees[0].stats, None);
    }

    #[test]
    fn mains_keep_repo_order_and_skip_errors() {
        let mut feed = Feed::default();
        let mut broken = repo(&[]);
        broken.path = "/broken".to_string();
        broken.error = Some("not a git repository".to_string());
        let mut last = repo(&[]);
        last.path = "/last".to_string();

        assert!(feed.mains().is_empty());

        feed.apply(Update::Repos(vec![repo(&[]), broken, last]));

        assert_eq!(feed.mains(), vec!["/m", "/last"]);
    }

    #[test]
    fn an_error_update_keeps_the_board() {
        let mut feed = Feed::default();
        feed.apply(Update::Repos(vec![repo(&["/w/a"])]));

        let board = feed.board(USER);

        feed.apply(Update::Error(Some("server down".to_string())));

        assert_eq!(feed.board(USER), board);

        feed.apply(Update::Error(None));

        assert_eq!(feed.board(USER), board);
    }
}
