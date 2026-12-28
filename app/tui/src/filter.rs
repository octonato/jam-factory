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

//! The filter of the Worktrees pane and the tabs of pane 3, and the matchers it uses.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::board::Row;
use crate::model::{Issue, Pr};

/// The query of a filter, and whether the keys edit it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Filter {
    pub query: String,
    /// Whether the keys edit the query.
    pub typing: bool,
}

/// What a key in typing mode does to the filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typed {
    /// The filter stays.
    Kept,
    /// The filter stays, and the selection moves by the delta.
    Moved(isize),
    /// The filter is gone.
    Removed,
}

impl Filter {
    /// A filter in typing mode, with an empty query.
    pub fn typing() -> Filter {
        Filter {
            query: String::new(),
            typing: true,
        }
    }

    /// Applies `key` in typing mode.
    pub fn type_key(&mut self, key: KeyEvent) -> Typed {
        let held = key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER);

        match key.code {
            KeyCode::Char(_) if held => {}
            KeyCode::Char(char) => self.query.push(char),
            KeyCode::Backspace => {
                self.query.pop();
            }
            KeyCode::Up => return Typed::Moved(-1),
            KeyCode::Down => return Typed::Moved(1),
            KeyCode::Enter if self.query.trim().is_empty() => return Typed::Removed,
            KeyCode::Enter => self.typing = false,
            KeyCode::Esc => return Typed::Removed,
            _ => {}
        }

        Typed::Kept
    }
}

/// Whether `text` holds the trimmed `query`, ignoring case. A blank query matches any text.
pub fn contains(text: &str, query: &str) -> bool {
    let query = query.trim();

    query.is_empty() || text.to_lowercase().contains(&query.to_lowercase())
}

/// Whether `#{number}`, the title or the author of `pr` holds `query`.
pub fn pr_matches(pr: &Pr, query: &str) -> bool {
    contains(&format!("#{}", pr.number), query)
        || contains(&pr.title, query)
        || contains(&pr.author, query)
}

/// Whether `#{number}`, the title, the author or an assignee of `issue` holds `query`.
pub fn issue_matches(issue: &Issue, query: &str) -> bool {
    contains(&format!("#{}", issue.number), query)
        || contains(&issue.title, query)
        || contains(&issue.author, query)
        || issue
            .assignees
            .iter()
            .any(|assignee| contains(assignee, query))
}

/// Whether the branch, `#{number}` of the PR, the title or the author of `row` holds `query`.
pub fn row_matches(row: &Row, query: &str) -> bool {
    contains(&row.branch, query)
        || row
            .pr
            .as_ref()
            .is_some_and(|pr| contains(&format!("#{}", pr.number), query))
        || row.title().is_some_and(|title| contains(title, query))
        || contains(&row.author, query)
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode::{Backspace, Char, Down, Enter, Esc, Up};

    use super::*;
    use crate::model::{Ci, Review, WorktreeStats};

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    /// The open PR `number` titled `title` by `author` on `branch`.
    fn pr(number: u64, title: &str, author: &str, branch: &str) -> Pr {
        Pr {
            number,
            title: title.to_string(),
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

    /// The unmarked row of `o/r` at `/w/{branch}` on `branch`, without PR or stats, authored by the user.
    fn row(branch: &str) -> Row {
        Row {
            worktree: format!("/w/{branch}"),
            main: "/s/o/r/main".to_string(),
            org: "o".to_string(),
            repo: "r".to_string(),
            branch: branch.to_string(),
            parent: None,
            pr: None,
            author: "me".to_string(),
            stats: None,
            marked: false,
            to_submit: false,
            rex: false,
            agents: Vec::new(),
        }
    }

    #[test]
    fn contains_ignores_case_and_trims_the_query() {
        assert!(contains("Fix Footer", " footer "));
        assert!(contains("Fix Footer", "FOOT"));
        assert!(contains("Écrire", "écr"));
        assert!(contains("abc", ""));
        assert!(contains("abc", "   "));
        assert!(!contains("abc", "x"));
    }

    #[test]
    fn a_pr_matches_its_number_title_and_author() {
        let pr = pr(212, "Jam Board TUI", "octonato", "jb-tui");

        for query in ["212", "#21", "#212", "board", "OCTO"] {
            assert!(pr_matches(&pr, query), "{query}");
        }

        for query in ["jb-tui", "#3", "2121"] {
            assert!(!pr_matches(&pr, query), "{query}");
        }
    }

    #[test]
    fn an_issue_matches_its_number_title_author_and_assignees() {
        let issue = Issue {
            number: 41,
            title: "Add an Issues tab".to_string(),
            author: "alice".to_string(),
            assignees: vec!["bob".to_string(), "carol".to_string()],
            body: "The body".to_string(),
            url: "https://github.com/o/r/issues/41".to_string(),
            slug: "add-an-issues-tab-41".to_string(),
        };

        for query in ["41", "#4", "issues TAB", "ALICE", "bob", "carol"] {
            assert!(issue_matches(&issue, query), "{query}");
        }

        for query in ["body", "github.com", "add-an", "bob, carol", "#5"] {
            assert!(!issue_matches(&issue, query), "{query}");
        }
    }

    #[test]
    fn a_row_matches_its_branch_number_title_and_author() {
        let with_pr = Row {
            pr: Some(pr(87, "Retry budget", "alice", "retry")),
            author: "alice".to_string(),
            ..row("retry")
        };
        let with_stats = Row {
            stats: Some(WorktreeStats {
                title: Some("fix: footer keys".to_string()),
                ..WorktreeStats::default()
            }),
            ..row("fix-footer")
        };

        for query in ["retry", "#87", "budget", "ALICE"] {
            assert!(row_matches(&with_pr, query), "{query}");
        }

        for query in ["fix-footer", "footer keys", "me"] {
            assert!(row_matches(&with_stats, query), "{query}");
        }

        assert!(!row_matches(&with_stats, "#87"));
        assert!(!row_matches(&with_pr, "/w/"));
    }

    #[test]
    fn type_key_edits_moves_and_applies() {
        let mut filter = Filter::typing();

        assert_eq!(filter.type_key(press(Char('a'))), Typed::Kept);
        assert_eq!(
            filter.type_key(KeyEvent::new(Char('B'), KeyModifiers::SHIFT)),
            Typed::Kept
        );
        assert_eq!(filter.query, "aB");

        assert_eq!(filter.type_key(press(Backspace)), Typed::Kept);
        assert_eq!(filter.query, "a");

        assert_eq!(filter.type_key(press(Up)), Typed::Moved(-1));
        assert_eq!(filter.type_key(press(Down)), Typed::Moved(1));
        assert!(filter.typing);

        assert_eq!(filter.type_key(press(Enter)), Typed::Kept);
        assert_eq!(
            filter,
            Filter {
                query: "a".to_string(),
                typing: false
            }
        );
    }

    #[test]
    fn enter_on_a_blank_query_and_esc_remove_the_filter() {
        let mut filter = Filter::typing();
        filter.type_key(press(Char(' ')));

        assert_eq!(filter.type_key(press(Enter)), Typed::Removed);
        assert_eq!(Filter::typing().type_key(press(Esc)), Typed::Removed);
    }

    #[test]
    fn keys_held_with_command_or_control_add_nothing() {
        let mut filter = Filter::typing();

        assert_eq!(
            filter.type_key(KeyEvent::new(Char('r'), KeyModifiers::SUPER)),
            Typed::Kept
        );
        assert_eq!(
            filter.type_key(KeyEvent::new(Char('x'), KeyModifiers::CONTROL)),
            Typed::Kept
        );
        assert_eq!(filter.query, "");
    }
}
