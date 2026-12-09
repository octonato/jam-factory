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

//! The rows of both panes. Built from the repos, their open PRs and the marks.

use std::collections::HashMap;

use crate::model::{Mark, Marks, Pr, Repo, Worktree};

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
    pub marked: bool,
}

/// The rows of the My work pane and of the Reviews pane.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Board {
    pub mine: Vec<Row>,
    pub reviews: Vec<Row>,
}

/// Builds the board from the linked worktrees of `repos`, their PRs in `prs` and the `marks`.
pub fn build(repos: &[Repo], prs: &HashMap<String, Vec<Pr>>, marks: &Marks, user: &str) -> Board {
    let mut board = Board::default();

    for repo in repos.iter().filter(|repo| repo.error.is_none()) {
        let open = prs.get(&repo.path).map_or(&[][..], Vec::as_slice);

        let mut rows: Vec<Row> = repo
            .worktrees
            .iter()
            .filter(|worktree| worktree.path != repo.path)
            .map(|worktree| row(repo, worktree, open))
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

/// The unmarked row for `worktree` in `repo`. It holds the first PR in `open` on the worktree's branch.
fn row(repo: &Repo, worktree: &Worktree, open: &[Pr]) -> Row {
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

    Row {
        worktree: worktree.path.clone(),
        org: repo.org.clone(),
        repo: repo.repo.clone(),
        branch,
        pr,
        marked: false,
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

    /// The unmarked row of `worktree` of `o/r` on `branch`, with `pr`.
    fn row(worktree: &str, branch: &str, pr: Option<Pr>) -> Row {
        Row {
            worktree: worktree.to_string(),
            org: "o".to_string(),
            repo: "r".to_string(),
            branch: branch.to_string(),
            pr,
            marked: false,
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

        let board = build(&repos, &prs, &Marks::default(), USER);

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

        let board = build(&repos, &prs, &Marks::default(), USER);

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

        let board = build(&repos, &prs, &Marks::default(), USER);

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

        let board = build(&repos, &HashMap::new(), &Marks::default(), USER);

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

        let board = build(&repos, &prs, &Marks::default(), USER);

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

        let board = build(&repos, &prs, &Marks::default(), USER);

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

        let board = build(&repos, &prs, &marks, USER);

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

        let board = build(&repos, &prs, &Marks::default(), USER);

        assert!(board.mine.is_empty());
        assert_eq!(paths(&board.reviews), vec!["/w/f"]);
    }
}
