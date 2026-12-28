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

//! The stacks of the Worktrees pane: child worktrees grouped under their parents.

use crate::board::{Item, Row};
use crate::model::StackState;

/// A root worktree and the worktrees that descend from it.
#[derive(Debug, Clone, PartialEq)]
pub struct Stack<'a> {
    pub name: &'a str,
    /// The root, then its descendants in tree order.
    pub rows: Vec<&'a Row>,
}

/// The most urgent need of a stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    SyncAgain,
    /// The number of worktrees to rebase.
    Rebase(usize),
    /// The number of worktrees to sync.
    Sync(usize),
    /// The number of worktrees that wait for their parent.
    Wait(usize),
    Nothing,
}

impl Stack<'_> {
    /// The most urgent need of the stack, or `None` before the stats of every worktree arrive.
    pub fn need(&self) -> Option<Need> {
        let states: Vec<Option<StackState>> = self.rows.iter().map(|row| row.state()).collect();
        let count = |state| states.iter().filter(|known| **known == Some(state)).count();

        if count(StackState::Rewritten) > 0 {
            return Some(Need::SyncAgain);
        }

        let needs = [
            (count(StackState::Rebase), Need::Rebase as fn(usize) -> Need),
            (count(StackState::Ahead), Need::Sync),
            (count(StackState::Waits), Need::Wait),
        ];

        needs
            .into_iter()
            .find(|(count, _)| *count > 0)
            .map(|(count, need)| need(count))
            .or_else(|| states.iter().all(Option::is_some).then_some(Need::Nothing))
    }
}

/// The place of a worktree in its stack.
#[derive(Debug, Clone, PartialEq)]
pub struct Place<'a> {
    /// The branch without the name it shares with its stack, else without its author.
    pub name: &'a str,
    /// The connectors before the name.
    pub connectors: String,
}

/// The lines of the `rows` of one repo: a stack line before the worktrees of each stack, and the other worktrees alone.
pub fn lines<'a>(rows: &[&'a Row]) -> Vec<Item<'a>> {
    let mut lines = Vec::with_capacity(rows.len());

    for row in rows.iter().copied() {
        if !has_root(row, rows) {
            lines.push(Item::Worktree(row, None));
        } else if parent(row, rows).is_none() {
            lines.extend(tree_lines(row, rows));
        }
    }

    lines
}

/// The lines of the worktrees that descend from `root`, with `root` first.
fn tree_lines<'a>(root: &'a Row, rows: &[&'a Row]) -> Vec<Item<'a>> {
    let mut tree = Vec::new();
    grow(root, rows, String::new(), "", &mut tree);

    if tree.len() == 1 {
        return vec![Item::Worktree(root, None)];
    }

    let members: Vec<&Row> = tree.iter().map(|(row, _)| *row).collect();
    let name = stack_name(root, &members);
    let last = tree.len() - 1;

    let worktrees = tree
        .into_iter()
        .enumerate()
        .map(|(index, (row, connectors))| {
            let rail = if index == last { "╰" } else { "│" };
            let place = Place {
                name: short_name(&row.branch, name),
                connectors: format!("{rail} {connectors}"),
            };

            Item::Worktree(row, Some(place))
        });

    std::iter::once(Item::Stack(Stack {
        name,
        rows: members,
    }))
    .chain(worktrees)
    .collect()
}

/// Adds `row` and its descendants to `tree`, each with its connectors. `trunk` holds the connectors of the lines below `row`.
fn grow<'a>(
    row: &'a Row,
    rows: &[&'a Row],
    connectors: String,
    trunk: &str,
    tree: &mut Vec<(&'a Row, String)>,
) {
    tree.push((row, connectors));

    let children: Vec<&Row> = rows
        .iter()
        .copied()
        .filter(|child| parent(child, rows).is_some_and(|parent| std::ptr::eq(parent, row)))
        .collect();

    for (index, child) in children.iter().enumerate() {
        let (branch, below) = if index + 1 == children.len() {
            ("└ ", "  ")
        } else {
            ("├ ", "│ ")
        };

        grow(
            child,
            rows,
            format!("{trunk}{branch}"),
            &format!("{trunk}{below}"),
            tree,
        );
    }
}

/// The row of `rows` on the parent of `row`.
fn parent<'a>(row: &Row, rows: &[&'a Row]) -> Option<&'a Row> {
    let parent = row.parent.as_deref()?;

    rows.iter().copied().find(|row| row.branch == parent)
}

/// Whether the parents of `row` in `rows` end at a root and form no cycle.
fn has_root(row: &Row, rows: &[&Row]) -> bool {
    let mut current = row;

    for _ in rows {
        match parent(current, rows) {
            Some(parent) => current = parent,
            None => return true,
        }
    }

    false
}

/// The branch of `root` up to its last dot when every branch of `members` shares it, else the whole branch.
fn stack_name<'a>(root: &'a Row, members: &[&Row]) -> &'a str {
    let branch = root.branch.as_str();
    let shared = branch.rsplit_once('.').map_or(branch, |(shared, _)| shared);

    let all_share = members
        .iter()
        .all(|row| within(&row.branch, shared).is_some());

    if all_share { shared } else { branch }
}

/// `branch` without the name of its stack, else without its author.
fn short_name<'a>(branch: &'a str, stack: &str) -> &'a str {
    within(branch, stack)
        .filter(|rest| !rest.is_empty())
        .unwrap_or_else(|| without_author(branch))
}

/// `branch` after its first slash, or the whole branch without one.
pub fn without_author(branch: &str) -> &str {
    branch.split_once('/').map_or(branch, |(_, name)| name)
}

/// The part of `branch` after `stack` and a dot, blank when they are equal, or `None` when `branch` does not share the name `stack`.
fn within<'a>(branch: &'a str, stack: &str) -> Option<&'a str> {
    let rest = branch.strip_prefix(stack)?;

    if rest.is_empty() {
        Some(rest)
    } else {
        rest.strip_prefix('.')
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{StackStats, WorktreeStats};

    /// The row of `branch` with the parent `parent`.
    fn row(branch: &str, parent: &str) -> Row {
        Row {
            worktree: format!("/w/{branch}"),
            main: "/s/o/r/main".to_string(),
            org: "o".to_string(),
            repo: "r".to_string(),
            branch: branch.to_string(),
            parent: Some(parent.to_string()),
            pr: None,
            author: "me".to_string(),
            stats: None,
            marked: false,
            to_submit: false,
            rex: false,
            agents: Vec::new(),
        }
    }

    fn with_state(branch: &str, state: StackState) -> Row {
        Row {
            stats: Some(WorktreeStats {
                stack: Some(StackStats { state, commits: 1 }),
                ..WorktreeStats::default()
            }),
            ..row(branch, "main")
        }
    }

    /// The lines of `rows` as text: a stack as its name and its size, and a worktree as its connectors and its name.
    fn texts(rows: &[Row]) -> Vec<String> {
        let rows: Vec<&Row> = rows.iter().collect();

        lines(&rows)
            .iter()
            .map(|item| match item {
                Item::Stack(stack) => format!("{} {}", stack.name, stack.rows.len()),
                Item::Worktree(_, Some(place)) => format!("{}{}", place.connectors, place.name),
                Item::Worktree(row, None) => row.branch.clone(),
                Item::Main(_) => unreachable!(),
            })
            .collect()
    }

    #[test]
    fn a_stack_is_a_tree_under_its_name() {
        let rows = [
            row("me/pay.api", "main"),
            row("me/pay.cart", "me/pay.ui"),
            row("me/pay.docs", "me/pay.api"),
            row("me/pay.tests", "me/pay.ui"),
            row("me/pay.ui", "me/pay.api"),
            row("me/zoom", "main"),
        ];

        assert_eq!(
            texts(&rows),
            [
                "me/pay 5",
                "│ api",
                "│ ├ docs",
                "│ └ ui",
                "│   ├ cart",
                "╰   └ tests",
                "me/zoom",
            ]
        );
    }

    #[test]
    fn a_stack_without_a_shared_name_takes_the_branch_of_its_root() {
        let rows = [row("me/index", "me/v1.search"), row("me/v1.search", "main")];

        assert_eq!(texts(&rows), ["me/v1.search 2", "│ v1.search", "╰ └ index"]);

        let rows = [row("me/theme", "main"), row("me/theme.dark", "me/theme")];

        assert_eq!(texts(&rows), ["me/theme 2", "│ theme", "╰ └ dark"]);
    }

    #[test]
    fn a_child_without_its_parent_in_the_rows_stands_alone() {
        assert_eq!(texts(&[row("me/b", "me/a")]), ["me/b"]);
    }

    #[test]
    fn worktrees_in_a_cycle_stand_alone() {
        let rows = [row("a", "b"), row("b", "a"), row("c", "a"), row("d", "d")];

        assert_eq!(texts(&rows), ["a", "b", "c", "d"]);
    }

    #[test]
    fn a_stack_gives_its_most_urgent_need() {
        let need = |states: &[StackState]| {
            let rows: Vec<Row> = states.iter().map(|state| with_state("a", *state)).collect();

            Stack {
                name: "a",
                rows: rows.iter().collect(),
            }
            .need()
        };

        use StackState::{Ahead, InStep, Rebase, Rewritten, Waits};

        assert_eq!(need(&[InStep, InStep]), Some(Need::Nothing));
        assert_eq!(need(&[InStep, Waits]), Some(Need::Wait(1)));
        assert_eq!(need(&[Ahead, Waits, InStep]), Some(Need::Sync(1)));
        assert_eq!(need(&[Ahead, Rebase, Rebase]), Some(Need::Rebase(2)));
        assert_eq!(need(&[Rebase, Rewritten, Waits]), Some(Need::SyncAgain));
    }

    #[test]
    fn a_stack_without_all_its_stats_is_not_in_step() {
        let known = with_state("a", StackState::InStep);
        let unknown = row("b", "a");

        let stack = Stack {
            name: "a",
            rows: vec![&known, &unknown],
        };

        assert_eq!(stack.need(), None);
    }
}
