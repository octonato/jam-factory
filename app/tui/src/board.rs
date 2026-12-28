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

//! The rows of the Worktrees and Repos panes. Built from the repos, their open PRs, the worktree stats, the GitHub data, the marks, the Rex session labels and the agent states.

use std::collections::{HashMap, HashSet};

use crate::agents::AgentState;
use crate::model::{
    Mark, Marks, Pr, Repo, RepoGithub, Review, StackState, StackStats, Worktree, WorktreeStats,
};
use crate::rex;
use crate::stack::{self, Place, Stack};

/// A linked worktree with the open PR its branch holds, if any.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The worktree path.
    pub worktree: String,
    /// The path of the main checkout.
    pub main: String,
    pub org: String,
    pub repo: String,
    /// The worktree's branch, or its short sha when HEAD is detached.
    pub branch: String,
    /// The branch this row's branch starts from.
    pub parent: Option<String>,
    pub pr: Option<Pr>,
    /// The PR author, else the user.
    pub author: String,
    /// The worktree's stats, or `None` before the first good read.
    pub stats: Option<WorktreeStats>,
    pub marked: bool,
    /// Whether the row's review has a comment to post.
    pub to_submit: bool,
    /// Whether a Rex session exists for the row.
    pub rex: bool,
    /// The states of the agentic sessions in the worktree, ordered by start time.
    pub agents: Vec<AgentState>,
}

/// The PR status of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// The open PR is a draft.
    Draft,
    /// The open PR is approved.
    Approved,
    /// The open PR has an open review request for the configured GitHub user.
    ReviewRequested,
    /// Any other open PR.
    ToReview,
    /// No open PR, and the worktree's work is merged.
    Merged,
}

/// The status of the open PR `pr`.
pub fn pr_status(pr: &Pr) -> Status {
    if pr.draft {
        Status::Draft
    } else if pr.review == Review::Approved {
        Status::Approved
    } else if pr.review_requested {
        Status::ReviewRequested
    } else {
        Status::ToReview
    }
}

impl Row {
    /// The PR status of the row, or `None` without an open PR and without merged work.
    pub fn status(&self) -> Option<Status> {
        let Some(pr) = &self.pr else {
            let merged = self.stats.as_ref().is_some_and(|stats| stats.merged);

            return merged.then_some(Status::Merged);
        };

        Some(pr_status(pr))
    }

    /// The PR title, else the stats title.
    pub fn title(&self) -> Option<&str> {
        match &self.pr {
            Some(pr) => Some(&pr.title),
            None => self.stats.as_ref()?.title.as_deref(),
        }
    }

    /// The stack state of the worktree with its number of commits, if any.
    pub fn stack(&self) -> Option<StackStats> {
        self.stats.as_ref()?.stack
    }

    /// The stack state of the worktree, if any.
    pub fn state(&self) -> Option<StackState> {
        self.stack().map(|stack| stack.state)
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

/// The main branch of a repo, with its counts and its open PRs.
#[derive(Debug, Clone, PartialEq)]
pub struct RepoRow {
    /// The path of the main checkout.
    pub main: String,
    pub org: String,
    pub repo: String,
    /// The GitHub `owner/name` of the repo.
    pub github: String,
    /// The config name, else the GitHub name, else the repo name.
    pub name: String,
    /// The open PRs, or `None` before the first listing.
    pub prs: Option<Vec<Pr>>,
    /// The number of linked worktrees.
    pub worktrees: usize,
    /// The branches of the linked worktrees.
    pub branches: HashSet<String>,
    /// The number of Rex sessions of the repo.
    pub terminals: usize,
    pub version: Option<String>,
    /// The numbers of the new PRs of the repo.
    pub new_prs: HashSet<u64>,
}

impl RepoRow {
    /// The URL of the repo on GitHub.
    pub fn github_url(&self) -> String {
        format!("https://github.com/{}", self.github)
    }

    /// The URL of the PR `number` on GitHub.
    pub fn pr_url(&self, number: u64) -> String {
        format!("{}/pull/{number}", self.github_url())
    }
}

/// A line of a pane: the main line of a repo, the stack line of a stack, or a worktree row with its place in its stack.
/// The selection skips a stack line.
#[derive(Debug, Clone, PartialEq)]
pub enum Item<'a> {
    Main(&'a RepoRow),
    Stack(Stack<'a>),
    Worktree(&'a Row, Option<Place<'a>>),
}

impl Item<'_> {
    /// The path of the main checkout of a main line, blank for a stack line, else the path of the worktree.
    pub fn path(&self) -> &str {
        match self {
            Item::Main(repo) => &repo.main,
            Item::Stack(_) => "",
            Item::Worktree(row, _) => &row.worktree,
        }
    }
}

/// The rows of the Worktrees and Repos panes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Board {
    pub worktrees: Vec<Row>,
    pub repos: Vec<RepoRow>,
}

impl Board {
    /// The repo row of the main checkout `main`.
    pub fn repo(&self, main: &str) -> Option<&RepoRow> {
        self.repos.iter().find(|repo| repo.main == main)
    }

    /// The rows whose parent is the branch of `row`.
    pub fn children(&self, row: &Row) -> Vec<&Row> {
        self.worktrees
            .iter()
            .filter(|child| child.main == row.main)
            .filter(|child| child.parent.as_deref() == Some(row.branch.as_str()))
            .collect()
    }

    /// The lines of the rows of `rows` where `visible` holds, grouped in stacks, with the main line of each repo before its rows.
    pub fn items<'a>(&'a self, rows: &'a [Row], visible: impl Fn(&Row) -> bool) -> Vec<Item<'a>> {
        let rows: Vec<&Row> = rows.iter().filter(|row| visible(row)).collect();
        let mut items = Vec::with_capacity(rows.len());

        for section in rows.chunk_by(|a, b| a.main == b.main) {
            items.extend(self.repo(&section[0].main).map(Item::Main));
            items.extend(stack::lines(section));
        }

        items
    }
}

/// Builds the board from the linked worktrees of `repos`, their PRs in `prs`, their `stats` keyed by worktree path,
/// the `github` data keyed by main checkout path, the `marks`, the Rex session labels in `rex` and the `agents` states keyed by worktree path.
#[allow(clippy::too_many_arguments)]
pub fn build(
    repos: &[Repo],
    prs: &HashMap<String, Vec<Pr>>,
    stats: &HashMap<String, WorktreeStats>,
    github: &HashMap<String, RepoGithub>,
    marks: &Marks,
    rex: &HashSet<String>,
    agents: &HashMap<String, Vec<AgentState>>,
    user: &str,
) -> Board {
    let mut board = Board::default();

    for repo in repos.iter().filter(|repo| repo.error.is_none()) {
        board.repos.push(repo_row(
            repo,
            prs.get(&repo.path),
            github.get(&repo.path),
            rex,
            marks,
        ));

        let open = prs.get(&repo.path).map_or(&[][..], Vec::as_slice);

        let mut rows: Vec<Row> = repo
            .worktrees
            .iter()
            .filter(|worktree| worktree.path != repo.path)
            .map(|worktree| row(repo, worktree, open, stats, rex, agents, user))
            .collect();

        rows.sort_by(|a, b| a.branch.cmp(&b.branch));

        for mut row in rows {
            row.marked = holds(&marks.notifications, &row) || holds(&marks.own, &row);
            row.to_submit = holds(&marks.to_submit, &row);
            board.worktrees.push(row);
        }
    }

    board
}

/// The repo row of `repo`, with its open PRs in `prs`, its `github` data, its sessions in `rex` and its new PRs in `marks`.
fn repo_row(
    repo: &Repo,
    prs: Option<&Vec<Pr>>,
    github: Option<&RepoGithub>,
    rex: &HashSet<String>,
    marks: &Marks,
) -> RepoRow {
    let linked: Vec<&Worktree> = repo
        .worktrees
        .iter()
        .filter(|worktree| worktree.path != repo.path)
        .collect();

    let name = repo
        .name
        .clone()
        .or_else(|| github.and_then(|github| github.name.clone()))
        .unwrap_or_else(|| repo.repo.clone());

    let terminals = rex
        .iter()
        .filter(|label| rex::in_repo(label, &repo.org, &repo.repo))
        .count();

    let new_prs = marks
        .new_prs
        .iter()
        .filter(|new| new.repo == repo.path)
        .flat_map(|new| new.numbers.iter().copied())
        .collect();

    RepoRow {
        main: repo.path.clone(),
        org: repo.org.clone(),
        repo: repo.repo.clone(),
        github: repo.github.clone(),
        name,
        prs: prs.cloned(),
        worktrees: linked.len(),
        branches: linked
            .iter()
            .filter_map(|worktree| worktree.branch.clone())
            .collect(),
        terminals,
        version: github.and_then(|github| github.version.clone()),
        new_prs,
    }
}

/// The unmarked row for `worktree` in `repo`, with the first PR in `open` on the worktree's branch, the worktree's entry of `stats`, whether `rex` holds the row's label, and the worktree's entry of `agents`.
fn row(
    repo: &Repo,
    worktree: &Worktree,
    open: &[Pr],
    stats: &HashMap<String, WorktreeStats>,
    rex: &HashSet<String>,
    agents: &HashMap<String, Vec<AgentState>>,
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
        main: repo.path.clone(),
        org: repo.org.clone(),
        repo: repo.repo.clone(),
        branch,
        parent: worktree.parent.clone(),
        pr,
        author,
        stats: stats.get(&worktree.path).cloned(),
        marked: false,
        to_submit: false,
        rex: rex.contains(&label),
        agents: agents.get(&worktree.path).cloned().unwrap_or_default(),
    }
}

/// Whether `marks` hold the worktree and PR number of `row`.
fn holds(marks: &[Mark], row: &Row) -> bool {
    row.pr.as_ref().is_some_and(|pr| {
        marks
            .iter()
            .any(|mark| mark.worktree == row.worktree && mark.number == pr.number)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Ci, NewPrs, Review};

    const USER: &str = "me";

    /// The main checkout `/s/{org}/{name}/main` with `worktrees`.
    fn repo(org: &str, name: &str, worktrees: Vec<Worktree>) -> Repo {
        Repo {
            org: org.to_string(),
            repo: name.to_string(),
            path: main(org, name),
            github: format!("gh-{org}/{name}"),
            name: None,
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
            parent: None,
        }
    }

    /// A linked worktree at `path` with a detached HEAD at `sha`.
    fn detached(path: &str, sha: &str) -> Worktree {
        Worktree {
            path: path.to_string(),
            branch: None,
            head: Some(sha.to_string()),
            parent: None,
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
            stack: None,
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

    /// The unmarked row of `worktree` of `o/r` on `branch`, with `pr`, no stats, no Rex session and no agent states.
    fn row(worktree: &str, branch: &str, pr: Option<Pr>) -> Row {
        let author = pr
            .as_ref()
            .map_or(USER, |pr| pr.author.as_str())
            .to_string();

        Row {
            worktree: worktree.to_string(),
            main: main("o", "r"),
            org: "o".to_string(),
            repo: "r".to_string(),
            branch: branch.to_string(),
            parent: None,
            pr,
            author,
            stats: None,
            marked: false,
            to_submit: false,
            rex: false,
            agents: Vec::new(),
        }
    }

    /// The worktree paths of `rows`, in order.
    fn paths(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|row| row.worktree.as_str()).collect()
    }

    #[test]
    fn rows_of_mine_and_others_share_one_list() {
        let repos = [repo("o", "r", vec![on("/w/a", "a"), on("/w/f", "alice/f")])];
        let prs = prs(vec![(main("o", "r"), vec![pr(2, "alice", "alice/f")])]);

        let board = build(
            &repos,
            &prs,
            &HashMap::new(),
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            &HashMap::new(),
            USER,
        );

        assert_eq!(paths(&board.worktrees), vec!["/w/a", "/w/f"]);
    }

    #[test]
    fn worktrees_without_a_pr_or_with_my_pr_are_mine() {
        let repos = [repo("o", "r", vec![on("/w/a", "a"), on("/w/b", "b")])];
        let prs = prs(vec![(main("o", "r"), vec![pr(1, USER, "b")])]);

        let board = build(
            &repos,
            &prs,
            &HashMap::new(),
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            &HashMap::new(),
            USER,
        );

        assert_eq!(
            board.worktrees,
            vec![
                row("/w/a", "a", None),
                row("/w/b", "b", Some(pr(1, USER, "b"))),
            ]
        );
    }

    #[test]
    fn worktrees_with_someone_elses_pr_are_theirs() {
        let repos = [repo("o", "r", vec![on("/w/f", "alice/f")])];
        let prs = prs(vec![(main("o", "r"), vec![pr(2, "alice", "alice/f")])]);

        let board = build(
            &repos,
            &prs,
            &HashMap::new(),
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            &HashMap::new(),
            USER,
        );

        assert_eq!(
            board.worktrees,
            vec![row("/w/f", "alice/f", Some(pr(2, "alice", "alice/f")))]
        );
        assert_eq!(board.worktrees[0].author, "alice");
    }

    #[test]
    fn a_detached_worktree_is_mine_with_its_short_sha() {
        let repos = [repo("o", "r", vec![detached("/w/d", "1234567")])];
        let prs = prs(vec![(main("o", "r"), vec![pr(3, "alice", "1234567")])]);

        let board = build(
            &repos,
            &prs,
            &HashMap::new(),
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            &HashMap::new(),
            USER,
        );

        assert_eq!(board.worktrees, vec![row("/w/d", "1234567", None)]);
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
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            &HashMap::new(),
            USER,
        );

        assert_eq!(paths(&board.worktrees), vec!["/w/f"]);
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
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            &HashMap::new(),
            USER,
        );

        let numbers = |rows: &[Row]| -> Vec<(String, Option<u64>)> {
            rows.iter()
                .map(|row| (row.worktree.clone(), row.pr.as_ref().map(|pr| pr.number)))
                .collect()
        };

        assert_eq!(
            numbers(&board.worktrees),
            vec![
                ("/w/a-f".to_string(), Some(1)),
                ("/w/b-f".to_string(), Some(2)),
                ("/w/c-f".to_string(), None),
            ]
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
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            &HashMap::new(),
            USER,
        );

        assert_eq!(
            paths(&board.worktrees),
            vec![
                "/w/z-a", "/w/z-b", "/w/z-c", "/w/z-y", "/w/a-a", "/w/a-b", "/w/a-x"
            ]
        );
    }

    #[test]
    fn a_row_is_marked_from_either_mark_list() {
        let repos = [repo(
            "o",
            "r",
            vec![
                on("/w/mine", "mine"),
                on("/w/mine-other", "mine-other"),
                on("/w/mine-no-pr", "mine-no-pr"),
                on("/w/review", "review"),
                on("/w/review-other", "review-other"),
                on("/w/stale", "stale"),
            ],
        )];
        let prs = prs(vec![(
            main("o", "r"),
            vec![
                pr(1, USER, "mine"),
                pr(2, USER, "mine-other"),
                pr(3, "alice", "review"),
                pr(4, "alice", "review-other"),
                pr(6, "alice", "stale"),
            ],
        )]);
        let marks = Marks {
            notifications: vec![
                mark("/w/review", 3),
                mark("/w/mine-other", 2),
                mark("/w/stale", 9),
            ],
            own: vec![
                mark("/w/mine", 1),
                mark("/w/review-other", 4),
                mark("/w/mine-no-pr", 5),
            ],
            to_submit: Vec::new(),
            new_prs: Vec::new(),
        };

        let board = build(
            &repos,
            &prs,
            &HashMap::new(),
            &HashMap::new(),
            &marks,
            &HashSet::new(),
            &HashMap::new(),
            USER,
        );

        let marked = |rows: &[Row]| -> Vec<(String, bool)> {
            rows.iter()
                .map(|row| (row.worktree.clone(), row.marked))
                .collect()
        };

        assert_eq!(
            marked(&board.worktrees),
            vec![
                ("/w/mine".to_string(), true),
                ("/w/mine-no-pr".to_string(), false),
                ("/w/mine-other".to_string(), true),
                ("/w/review".to_string(), true),
                ("/w/review-other".to_string(), true),
                ("/w/stale".to_string(), false),
            ]
        );
    }

    #[test]
    fn a_row_is_to_submit_when_its_worktree_and_pr_match() {
        let repos = [repo(
            "o",
            "r",
            vec![
                on("/w/no-pr", "no-pr"),
                on("/w/other-pr", "other-pr"),
                on("/w/other-worktree", "other-worktree"),
                on("/w/review", "review"),
            ],
        )];
        let prs = prs(vec![(
            main("o", "r"),
            vec![
                pr(1, "alice", "other-pr"),
                pr(2, "alice", "other-worktree"),
                pr(3, "alice", "review"),
            ],
        )]);
        let marks = Marks {
            to_submit: vec![
                mark("/w/no-pr", 4),
                mark("/w/other-pr", 9),
                mark("/w/gone", 2),
                mark("/w/review", 3),
            ],
            ..Marks::default()
        };

        let board = build(
            &repos,
            &prs,
            &HashMap::new(),
            &HashMap::new(),
            &marks,
            &HashSet::new(),
            &HashMap::new(),
            USER,
        );

        let rows: Vec<(&str, bool, bool)> = board
            .worktrees
            .iter()
            .map(|row| (row.worktree.as_str(), row.to_submit, row.marked))
            .collect();

        assert_eq!(
            rows,
            vec![
                ("/w/no-pr", false, false),
                ("/w/other-pr", false, false),
                ("/w/other-worktree", false, false),
                ("/w/review", true, false),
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
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            &HashMap::new(),
            USER,
        );

        assert_eq!(paths(&board.worktrees), vec!["/w/f"]);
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

        let board = build(
            &repos,
            &prs,
            &worktree_stats,
            &HashMap::new(),
            &Marks::default(),
            &rex,
            &HashMap::new(),
            USER,
        );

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
            summary(&board.worktrees),
            vec![
                (
                    "/w/a".to_string(),
                    USER.to_string(),
                    Some(stats("/w/a")),
                    true
                ),
                (
                    "/w/f".to_string(),
                    "alice".to_string(),
                    Some(stats("/w/f")),
                    true
                ),
                ("/w/b".to_string(), USER.to_string(), None, false),
                ("/w/g".to_string(), "bob".to_string(), None, false),
            ]
        );
    }

    #[test]
    fn rows_carry_the_agent_states_of_their_worktree() {
        let repos = [repo(
            "o",
            "r",
            vec![on("/w/a", "a"), on("/w/b", "b"), on("/w/f", "alice/f")],
        )];
        let prs = prs(vec![(main("o", "r"), vec![pr(1, "alice", "alice/f")])]);
        let agents = HashMap::from([
            (
                "/w/a".to_string(),
                vec![AgentState::Done, AgentState::Working],
            ),
            ("/w/f".to_string(), vec![AgentState::Blocked]),
            ("/w/x".to_string(), vec![AgentState::Idle]),
        ]);

        let board = build(
            &repos,
            &prs,
            &HashMap::new(),
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            &agents,
            USER,
        );

        let states: Vec<(&str, &[AgentState])> = board
            .worktrees
            .iter()
            .map(|row| (row.worktree.as_str(), row.agents.as_slice()))
            .collect();

        assert_eq!(
            states,
            vec![
                ("/w/a", &[AgentState::Done, AgentState::Working][..]),
                ("/w/f", &[AgentState::Blocked][..]),
                ("/w/b", &[][..]),
            ]
        );
    }

    #[test]
    fn repo_rows_carry_the_counts_the_version_and_the_prs() {
        let repos = [repo(
            "o",
            "r",
            vec![
                on(&main("o", "r"), "main"),
                on("/w/a", "a"),
                on("/w/f", "alice/f"),
                detached("/w/d", "1234567"),
            ],
        )];
        let prs = prs(vec![(main("o", "r"), vec![pr(1, "alice", "alice/f")])]);
        let github = HashMap::from([(
            main("o", "r"),
            RepoGithub {
                error: None,
                name: Some("gh-r".to_string()),
                version: Some("v1.2.0".to_string()),
            },
        )]);
        let rex: HashSet<String> = ["me@o/r/a", "alice@o/r/f", "me@o/other/a", "me@x/r/a"]
            .into_iter()
            .map(str::to_string)
            .collect();

        let board = build(
            &repos,
            &prs,
            &HashMap::new(),
            &github,
            &Marks::default(),
            &rex,
            &HashMap::new(),
            USER,
        );

        assert_eq!(
            board.repos,
            vec![RepoRow {
                main: main("o", "r"),
                org: "o".to_string(),
                repo: "r".to_string(),
                github: "gh-o/r".to_string(),
                name: "gh-r".to_string(),
                prs: Some(vec![pr(1, "alice", "alice/f")]),
                worktrees: 3,
                branches: HashSet::from(["a".to_string(), "alice/f".to_string()]),
                terminals: 2,
                version: Some("v1.2.0".to_string()),
                new_prs: HashSet::new(),
            }]
        );
    }

    #[test]
    fn a_repo_row_holds_its_new_prs() {
        let repos = [repo("o", "a", vec![]), repo("o", "b", vec![])];
        let marks = Marks {
            new_prs: vec![
                NewPrs {
                    repo: main("o", "a"),
                    numbers: vec![2, 5],
                },
                NewPrs {
                    repo: main("o", "gone"),
                    numbers: vec![9],
                },
            ],
            ..Marks::default()
        };

        let board = build(
            &repos,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &marks,
            &HashSet::new(),
            &HashMap::new(),
            USER,
        );

        let new_prs: Vec<(&str, &HashSet<u64>)> = board
            .repos
            .iter()
            .map(|repo| (repo.repo.as_str(), &repo.new_prs))
            .collect();

        assert_eq!(
            new_prs,
            vec![("a", &HashSet::from([2, 5])), ("b", &HashSet::new())]
        );
    }

    #[test]
    fn the_repo_name_is_the_config_name_else_the_github_name_else_the_repo() {
        let named = Repo {
            name: Some("Our".to_string()),
            ..repo("o", "named", vec![])
        };
        let repos = [
            named,
            repo("o", "github", vec![]),
            repo("o", "plain", vec![]),
        ];
        let github = HashMap::from([
            (
                main("o", "named"),
                RepoGithub {
                    error: None,
                    name: Some("gh-named".to_string()),
                    version: None,
                },
            ),
            (
                main("o", "github"),
                RepoGithub {
                    error: None,
                    name: Some("gh-github".to_string()),
                    version: None,
                },
            ),
        ]);

        let board = build(
            &repos,
            &HashMap::new(),
            &HashMap::new(),
            &github,
            &Marks::default(),
            &HashSet::new(),
            &HashMap::new(),
            USER,
        );

        let names: Vec<(&str, Option<&Vec<Pr>>)> = board
            .repos
            .iter()
            .map(|repo| (repo.name.as_str(), repo.prs.as_ref()))
            .collect();

        assert_eq!(
            names,
            vec![("Our", None), ("gh-github", None), ("plain", None)]
        );
    }

    #[test]
    fn a_repo_with_an_error_has_no_repo_row() {
        let broken = Repo {
            error: Some("not a git repository".to_string()),
            ..repo("o", "broken", vec![])
        };

        let board = build(
            &[broken, repo("o", "r", vec![])],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            &HashMap::new(),
            USER,
        );

        let mains: Vec<&str> = board.repos.iter().map(|repo| repo.main.as_str()).collect();

        assert_eq!(mains, vec![main("o", "r")]);
    }

    #[test]
    fn items_put_the_main_line_before_the_rows_of_each_repo() {
        let repos = [
            repo("o", "a", vec![on("/w/a-x", "x"), on("/w/a-y", "y")]),
            repo("o", "b", vec![on("/w/b-x", "x")]),
            repo("o", "c", vec![]),
        ];

        let board = build(
            &repos,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            &HashMap::new(),
            USER,
        );

        let paths: Vec<String> = board
            .items(&board.worktrees, |_| true)
            .iter()
            .map(|item| item.path().to_string())
            .collect();

        assert_eq!(
            paths,
            vec![
                main("o", "a"),
                "/w/a-x".to_string(),
                "/w/a-y".to_string(),
                main("o", "b"),
                "/w/b-x".to_string()
            ]
        );
        assert!(board.items(&[], |_| true).is_empty());
    }

    #[test]
    fn items_group_a_child_under_its_parent_in_the_same_repo() {
        let child = |path: &str, branch: &str| Worktree {
            parent: Some("a".to_string()),
            ..on(path, branch)
        };
        let repos = [
            repo("o", "a", vec![on("/w/a-a", "a"), child("/w/a-b", "a.b")]),
            repo("o", "b", vec![child("/w/b-b", "a.b")]),
        ];

        let board = build(
            &repos,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            &HashMap::new(),
            USER,
        );

        let kinds: Vec<&str> = board
            .items(&board.worktrees, |_| true)
            .iter()
            .map(|item| match item {
                Item::Main(_) => "main",
                Item::Stack(_) => "stack",
                Item::Worktree(_, Some(_)) => "stacked",
                Item::Worktree(_, None) => "alone",
            })
            .collect();

        assert_eq!(
            kinds,
            ["main", "stack", "stacked", "stacked", "main", "alone"]
        );
        assert_eq!(board.children(&board.worktrees[0]).len(), 1);
        assert!(board.children(&board.worktrees[1]).is_empty());
    }

    #[test]
    fn items_leave_out_the_main_line_of_a_repo_without_visible_rows() {
        let repos = [
            repo("o", "a", vec![on("/w/a-x", "x"), on("/w/a-y", "y")]),
            repo("o", "b", vec![on("/w/b-x", "x")]),
        ];

        let board = build(
            &repos,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &Marks::default(),
            &HashSet::new(),
            &HashMap::new(),
            USER,
        );

        let paths: Vec<String> = board
            .items(&board.worktrees, |row| {
                row.worktree != "/w/a-x" && row.worktree != "/w/b-x"
            })
            .iter()
            .map(|item| item.path().to_string())
            .collect();

        assert_eq!(paths, vec![main("o", "a"), "/w/a-y".to_string()]);
    }

    #[test]
    fn pr_status_ignores_the_worktree() {
        assert_eq!(pr_status(&pr(1, USER, "a")), Status::ToReview);
        assert_eq!(
            pr_status(&Pr {
                draft: true,
                ..pr(1, USER, "a")
            }),
            Status::Draft
        );
    }
}
