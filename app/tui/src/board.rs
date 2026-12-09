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

//! The rows of both panes. Built from the repos, their open PRs, the worktree stats, the marks and the Rex session labels.

use std::collections::{HashMap, HashSet};

use crate::model::{Mark, Marks, Pr, Repo, Review, Worktree, WorktreeStats};
use crate::rex;

/// A linked worktree with the open PR its branch holds, if any.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The worktree path.
    pub worktree: String,
    pub org: String,
    pub repo: String,
    /// The worktree's branch, or its short sha when HEAD is detached.
    pub branch: String,
    pub pr: Option<Pr>,
    /// The PR author in the Reviews pane, else the user.
    pub author: String,
    /// The worktree's stats, or `None` before the first good read.
    pub stats: Option<WorktreeStats>,
    pub marked: bool,
    /// Whether a Rex session exists for the row.
    pub rex: bool,
}

/// The PR status of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// The open PR is a draft.
    Draft,
    /// The open PR is approved.
    Approved,
    /// The open PR has an open review request.
    ReviewRequested,
    /// Any other open PR.
    ToReview,
    /// No open PR, and the worktree's work is merged.
    Merged,
}

impl Row {
    /// The PR status of the row, or `None` without an open PR and without merged work.
    pub fn status(&self) -> Option<Status> {
        let Some(pr) = &self.pr else {
            let merged = self.stats.as_ref().is_some_and(|stats| stats.merged);

            return merged.then_some(Status::Merged);
        };

        let status = if pr.draft {
            Status::Draft
        } else if pr.review == Review::Approved {
            Status::Approved
        } else if pr.review_requested {
            Status::ReviewRequested
        } else {
            Status::ToReview
        };

        Some(status)
    }

    /// The PR title, else the stats title.
    pub fn title(&self) -> Option<&str> {
        match &self.pr {
            Some(pr) => Some(&pr.title),
            None => self.stats.as_ref()?.title.as_deref(),
        }
    }

    /// The added and deleted lines of the PR, else of the stats when both are known.
    pub fn lines(&self) -> Option<(u64, u64)> {
        match &self.pr {
            Some(pr) => Some((pr.additions, pr.deletions)),
            None => {
                let stats = self.stats.as_ref()?;

                Some((stats.additions?, stats.deletions?))
            }
        }
    }
}

/// The rows of the My work pane and of the Reviews pane.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Board {
    pub mine: Vec<Row>,
    pub reviews: Vec<Row>,
}

/// Builds the board from the linked worktrees of `repos`, their PRs in `prs`, their `stats` keyed by worktree path, the `marks` and the Rex session labels in `rex`.
pub fn build(
    repos: &[Repo],
    prs: &HashMap<String, Vec<Pr>>,
    stats: &HashMap<String, WorktreeStats>,
    marks: &Marks,
    rex: &HashSet<String>,
    user: &str,
) -> Board {
    let mut board = Board::default();

    for repo in repos.iter().filter(|repo| repo.error.is_none()) {
        let open = prs.get(&repo.path).map_or(&[][..], Vec::as_slice);

        let mut rows: Vec<Row> = repo
            .worktrees
            .iter()
            .filter(|worktree| worktree.path != repo.path)
            .map(|worktree| row(repo, worktree, open, stats, rex, user))
            .collect();

        rows.sort_by(|a, b| a.branch.cmp(&b.branch));

        for mut row in rows {
            let (pane, pane_marks) = if row.pr.as_ref().is_none_or(|pr| pr.author == user) {
                (&mut board.mine, &marks.own)
            } else {
                (&mut board.reviews, &marks.notifications)
            };

            row.marked = is_marked(&row, pane_marks);
            pane.push(row);
        }
    }

    board
}

/// The unmarked row for `worktree` in `repo`, with the first PR in `open` on the worktree's branch, the worktree's entry of `stats`, and whether `rex` holds the row's label.
fn row(
    repo: &Repo,
    worktree: &Worktree,
    open: &[Pr],
    stats: &HashMap<String, WorktreeStats>,
    rex: &HashSet<String>,
    user: &str,
) -> Row {
    let pr = worktree
        .branch
        .as_ref()
        .and_then(|branch| open.iter().find(|pr| &pr.branch == branch))
        .cloned();

    let branch = worktree
        .branch
        .clone()
        .or_else(|| worktree.head.clone())
        .unwrap_or_default();

    let author = pr
        .as_ref()
        .map_or(user, |pr| pr.author.as_str())
        .to_string();
    let label = rex::label(&author, &repo.org, &repo.repo, &branch);

    Row {
        worktree: worktree.path.clone(),
        org: repo.org.clone(),
        repo: repo.repo.clone(),
        branch,
        pr,
        author,
        stats: stats.get(&worktree.path).cloned(),
        marked: false,
        rex: rex.contains(&label),
    }
}

/// Whether `marks` has a mark for the worktree and PR number of `row`.
fn is_marked(row: &Row, marks: &[Mark]) -> bool {
    row.pr.as_ref().is_some_and(|pr| {
        marks
            .iter()
            .any(|mark| mark.worktree == row.worktree && mark.number == pr.number)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Ci, Review};

    const USER: &str = "me";

    /// The main checkout `/s/{org}/{name}/main` with `worktrees`.
    fn repo(org: &str, name: &str, worktrees: Vec<Worktree>) -> Repo {
        Repo {
            org: org.to_string(),
            repo: name.to_string(),
            path: main(org, name),
            error: None,
            worktrees,
        }
    }

    /// The path of the main checkout of `org/name`.
    fn main(org: &str, name: &str) -> String {
        format!("/s/{org}/{name}/main")
    }

    /// A linked worktree at `path` on `branch`.
    fn on(path: &str, branch: &str) -> Worktree {
        Worktree {
            path: path.to_string(),
            branch: Some(branch.to_string()),
            head: None,
        }
    }

    /// A linked worktree at `path` with a detached HEAD at `sha`.
    fn detached(path: &str, sha: &str) -> Worktree {
        Worktree {
            path: path.to_string(),
            branch: None,
            head: Some(sha.to_string()),
        }
    }

    /// The open PR `number` by `author` on `branch`.
    fn pr(number: u64, author: &str, branch: &str) -> Pr {
        Pr {
            number,
            title: format!("PR {number}"),
            author: author.to_string(),
            branch: branch.to_string(),
            draft: false,
            ci: Ci::None,
            review: Review::None,
            additions: 0,
            deletions: 0,
            review_requested: false,
        }
    }

    /// The unmerged stats of the worktree `path`, with the title `feat: {path}`, 3 added lines and 1 deleted line.
    fn stats(path: &str) -> WorktreeStats {
        WorktreeStats {
            path: path.to_string(),
            title: Some(format!("feat: {path}")),
            additions: Some(3),
            deletions: Some(1),
            merged: false,
        }
    }

    /// The PRs of each main checkout, keyed by its path.
    fn prs(entries: Vec<(String, Vec<Pr>)>) -> HashMap<String, Vec<Pr>> {
        entries.into_iter().collect()
    }

    /// The mark of the PR `number` in `worktree`.
    fn mark(worktree: &str, number: u64) -> Mark {
        Mark {
            repo: main("o", "r"),
            number,
            worktree: worktree.to_string(),
        }
    }

    /// The unmarked row of `worktree` of `o/r` on `branch`, with `pr`, no stats and no Rex session.
    fn row(worktree: &str, branch: &str, pr: Option<Pr>) -> Row {
        let author = pr
            .as_ref()
            .map_or(USER, |pr| pr.author.as_str())
            .to_string();

        Row {
            worktree: worktree.to_string(),
            org: "o".to_string(),
            repo: "r".to_string(),
            branch: branch.to_string(),
            pr,
            author,
            stats: None,
            marked: false,
            rex: false,
        }
    }

    /// The worktree paths of `rows`, in order.
    fn paths(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|row| row.worktree.as_str()).collect()
    }

    #[test]
    fn worktrees_without_a_pr_or_with_my_pr_are_mine() {
        let repos = [repo("o", "r", vec![on("/w/a", "a"), on("/w/b", "b")])];
        let prs = prs(vec![(main("o", "r"), vec![pr(1, USER, "b")])]);

        let board = build(
            &repos,
            &prs,
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            USER,
        );

        assert_eq!(
            board,
            Board {
                mine: vec![
                    row("/w/a", "a", None),
                    row("/w/b", "b", Some(pr(1, USER, "b"))),
                ],
                reviews: vec![],
            }
        );
    }

    #[test]
    fn worktrees_with_someone_elses_pr_are_reviews() {
        let repos = [repo("o", "r", vec![on("/w/f", "alice/f")])];
        let prs = prs(vec![(main("o", "r"), vec![pr(2, "alice", "alice/f")])]);

        let board = build(
            &repos,
            &prs,
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            USER,
        );

        assert_eq!(
            board,
            Board {
                mine: vec![],
                reviews: vec![row("/w/f", "alice/f", Some(pr(2, "alice", "alice/f")))],
            }
        );
    }

    #[test]
    fn a_detached_worktree_is_mine_with_its_short_sha() {
        let repos = [repo("o", "r", vec![detached("/w/d", "1234567")])];
        let prs = prs(vec![(main("o", "r"), vec![pr(3, "alice", "1234567")])]);

        let board = build(
            &repos,
            &prs,
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            USER,
        );

        assert_eq!(
            board,
            Board {
                mine: vec![row("/w/d", "1234567", None)],
                reviews: vec![],
            }
        );
    }

    #[test]
    fn the_main_checkout_has_no_row() {
        let repos = [repo(
            "o",
            "r",
            vec![on(&main("o", "r"), "main"), on("/w/f", "f")],
        )];

        let board = build(
            &repos,
            &HashMap::new(),
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            USER,
        );

        assert_eq!(paths(&board.mine), vec!["/w/f"]);
        assert!(board.reviews.is_empty());
    }

    #[test]
    fn matching_stays_within_the_main_checkout() {
        let repos = [
            repo("o", "a", vec![on("/w/a-f", "f")]),
            repo("o", "b", vec![on("/w/b-f", "f")]),
            repo("o", "c", vec![on("/w/c-f", "f")]),
        ];
        let prs = prs(vec![
            (main("o", "a"), vec![pr(9, "bob", "g"), pr(1, "alice", "f")]),
            (main("o", "b"), vec![pr(2, USER, "f")]),
        ]);

        let board = build(
            &repos,
            &prs,
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            USER,
        );

        let numbers = |rows: &[Row]| -> Vec<(String, Option<u64>)> {
            rows.iter()
                .map(|row| (row.worktree.clone(), row.pr.as_ref().map(|pr| pr.number)))
                .collect()
        };

        assert_eq!(
            numbers(&board.mine),
            vec![
                ("/w/b-f".to_string(), Some(2)),
                ("/w/c-f".to_string(), None),
            ]
        );
        assert_eq!(
            numbers(&board.reviews),
            vec![("/w/a-f".to_string(), Some(1))]
        );
    }

    #[test]
    fn rows_follow_repo_order_then_branch() {
        let repos = [
            repo(
                "o",
                "z",
                vec![
                    on("/w/z-c", "c"),
                    on("/w/z-b", "b"),
                    on("/w/z-y", "y"),
                    on("/w/z-a", "a"),
                ],
            ),
            repo(
                "o",
                "a",
                vec![on("/w/a-x", "x"), on("/w/a-b", "b"), on("/w/a-a", "a")],
            ),
        ];
        let prs = prs(vec![
            (main("o", "z"), vec![pr(1, "alice", "y"), pr(2, "bob", "b")]),
            (main("o", "a"), vec![pr(3, "carol", "x"), pr(4, USER, "a")]),
        ]);

        let board = build(
            &repos,
            &prs,
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            USER,
        );

        assert_eq!(
            paths(&board.mine),
            vec!["/w/z-a", "/w/z-c", "/w/a-a", "/w/a-b"]
        );
        assert_eq!(paths(&board.reviews), vec!["/w/z-b", "/w/z-y", "/w/a-x"]);
    }

    #[test]
    fn marks_come_from_own_for_mine_and_notifications_for_reviews() {
        let repos = [repo(
            "o",
            "r",
            vec![
                on("/w/mine", "mine"),
                on("/w/mine-other", "mine-other"),
                on("/w/mine-no-pr", "mine-no-pr"),
                on("/w/review", "review"),
                on("/w/review-other", "review-other"),
            ],
        )];
        let prs = prs(vec![(
            main("o", "r"),
            vec![
                pr(1, USER, "mine"),
                pr(2, USER, "mine-other"),
                pr(3, "alice", "review"),
                pr(4, "alice", "review-other"),
            ],
        )]);
        let marks = Marks {
            notifications: vec![
                mark("/w/review", 3),
                mark("/w/mine-other", 2),
                mark("/w/review-other", 9),
            ],
            own: vec![
                mark("/w/mine", 1),
                mark("/w/review-other", 4),
                mark("/w/mine-no-pr", 5),
            ],
        };

        let board = build(&repos, &prs, &HashMap::new(), &marks, &HashSet::new(), USER);

        let marked = |rows: &[Row]| -> Vec<(String, bool)> {
            rows.iter()
                .map(|row| (row.worktree.clone(), row.marked))
                .collect()
        };

        assert_eq!(
            marked(&board.mine),
            vec![
                ("/w/mine".to_string(), true),
                ("/w/mine-no-pr".to_string(), false),
                ("/w/mine-other".to_string(), false),
            ]
        );
        assert_eq!(
            marked(&board.reviews),
            vec![
                ("/w/review".to_string(), true),
                ("/w/review-other".to_string(), false),
            ]
        );
    }

    #[test]
    fn a_repo_with_an_error_has_no_rows() {
        let broken = Repo {
            error: Some("git worktree list failed".to_string()),
            ..repo("o", "broken", vec![on("/w/broken-f", "f")])
        };
        let repos = [broken, repo("o", "r", vec![on("/w/f", "f")])];
        let prs = prs(vec![
            (main("o", "broken"), vec![pr(1, "alice", "f")]),
            (main("o", "r"), vec![pr(2, "alice", "f")]),
        ]);

        let board = build(
            &repos,
            &prs,
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            USER,
        );

        assert!(board.mine.is_empty());
        assert_eq!(paths(&board.reviews), vec!["/w/f"]);
    }

    #[test]
    fn status_follows_the_spec_order() {
        let status = |pr: Option<Pr>, stats: Option<WorktreeStats>| {
            Row {
                stats,
                ..row("/w/a", "a", pr)
            }
            .status()
        };
        let open = || pr(1, USER, "a");
        let merged = || {
            Some(WorktreeStats {
                merged: true,
                ..stats("/w/a")
            })
        };

        let draft_and_approved = Pr {
            draft: true,
            review: Review::Approved,
            ..open()
        };
        let approved_and_requested = Pr {
            review: Review::Approved,
            review_requested: true,
            ..open()
        };
        let requested = Pr {
            review_requested: true,
            ..open()
        };
        let changes_requested = Pr {
            review: Review::ChangesRequested,
            ..open()
        };

        assert_eq!(status(Some(draft_and_approved), None), Some(Status::Draft));
        assert_eq!(
            status(Some(approved_and_requested), None),
            Some(Status::Approved)
        );
        assert_eq!(status(Some(requested), None), Some(Status::ReviewRequested));
        assert_eq!(
            status(Some(changes_requested), None),
            Some(Status::ToReview)
        );
        assert_eq!(status(None, merged()), Some(Status::Merged));
        assert_eq!(status(None, Some(stats("/w/a"))), None);
        assert_eq!(status(None, None), None);
        assert_eq!(status(Some(open()), merged()), Some(Status::ToReview));
    }

    #[test]
    fn title_and_lines_fall_back_to_the_stats() {
        let with_pr = Row {
            stats: Some(stats("/w/a")),
            ..row(
                "/w/a",
                "a",
                Some(Pr {
                    additions: 120,
                    deletions: 12,
                    ..pr(1, USER, "a")
                }),
            )
        };

        assert_eq!(with_pr.title(), Some("PR 1"));
        assert_eq!(with_pr.lines(), Some((120, 12)));

        let without_pr = Row {
            stats: Some(stats("/w/a")),
            ..row("/w/a", "a", None)
        };

        assert_eq!(without_pr.title(), Some("feat: /w/a"));
        assert_eq!(without_pr.lines(), Some((3, 1)));

        let unknown_lines = Row {
            stats: Some(WorktreeStats {
                additions: None,
                ..stats("/w/a")
            }),
            ..row("/w/a", "a", None)
        };

        assert_eq!(unknown_lines.lines(), None);

        let without_stats = row("/w/a", "a", None);

        assert_eq!(without_stats.title(), None);
        assert_eq!(without_stats.lines(), None);
    }

    #[test]
    fn rows_carry_author_stats_and_rex() {
        let repos = [repo(
            "o",
            "r",
            vec![
                on("/w/a", "a"),
                on("/w/b", "b"),
                on("/w/f", "alice/f"),
                on("/w/g", "bob/g"),
            ],
        )];
        let prs = prs(vec![(
            main("o", "r"),
            vec![pr(1, "alice", "alice/f"), pr(2, "bob", "bob/g")],
        )]);
        let worktree_stats: HashMap<String, WorktreeStats> = ["/w/a", "/w/f"]
            .into_iter()
            .map(|path| (path.to_string(), stats(path)))
            .collect();
        let rex: HashSet<String> = ["me@o/r/a", "alice@o/r/f", "me@o/r/g"]
            .into_iter()
            .map(str::to_string)
            .collect();

        let board = build(&repos, &prs, &worktree_stats, &Marks::default(), &rex, USER);

        let summary = |rows: &[Row]| -> Vec<(String, String, Option<WorktreeStats>, bool)> {
            rows.iter()
                .map(|row| {
                    (
                        row.worktree.clone(),
                        row.author.clone(),
                        row.stats.clone(),
                        row.rex,
                    )
                })
                .collect()
        };

        assert_eq!(
            summary(&board.mine),
            vec![
                (
                    "/w/a".to_string(),
                    USER.to_string(),
                    Some(stats("/w/a")),
                    true
                ),
                ("/w/b".to_string(), USER.to_string(), None, false),
            ]
        );
        assert_eq!(
            summary(&board.reviews),
            vec![
                (
                    "/w/f".to_string(),
                    "alice".to_string(),
                    Some(stats("/w/f")),
                    true
                ),
                ("/w/g".to_string(), "bob".to_string(), None, false),
            ]
        );
    }
}
