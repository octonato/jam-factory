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

//! The state of the TUI.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::board::{Board, Row};
use crate::branch::Reset;

/// A pane of the TUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pane {
    /// The My work pane.
    #[default]
    Mine,
    /// The Reviews pane.
    Reviews,
}

/// What a key asks the TUI to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Opens `worktree` in `tool`, `zed` or `intellij`.
    Open {
        tool: &'static str,
        worktree: String,
    },
    /// Runs lazygit in `worktree`.
    Lazygit { worktree: String },
    /// Opens the Rex session of `row`, labelled with `author`.
    Rex { author: String, row: Box<Row> },
    /// Runs `claude /jam:review` in a new tab of the Rex session of `row`, labelled with `author`.
    Review { author: String, row: Box<Row> },
    /// Opens `worktree` in Jam Board Desktop.
    Board { worktree: String },
    /// Dismisses the mark of the PR `number` in `worktree`.
    Dismiss { worktree: String, number: u64 },
    /// Removes `worktree` and its branch. With `force`, it removes an unmerged worktree too.
    Delete { worktree: String, force: bool },
    /// Fetches the upstream of `branch` in `worktree` and compares the branch with it.
    CheckBranch { worktree: String, branch: String },
    /// Resets a branch to its upstream.
    ResetBranch(Reset),
    /// Lists the PRs of every repo now.
    RefreshPrs,
    /// Quits the TUI.
    Quit,
}

/// What a finished action asks the TUI to show.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Nothing.
    Done,
    /// A notice in the footer.
    Notice(String),
    /// The dialog that confirms a branch reset.
    ConfirmReset(Reset),
}

/// A dialog that asks to confirm an action.
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    /// Asks to quit the TUI.
    Quit,
    /// Asks to delete the worktree of `branch`. `unmerged` adds a warning.
    Delete {
        worktree: String,
        branch: String,
        unmerged: bool,
        force: bool,
    },
    /// Asks to reset a branch to its upstream.
    Reset(Reset),
}

impl Dialog {
    /// The key that confirms the dialog.
    pub fn confirm_key(&self) -> char {
        match self {
            Dialog::Quit => 'q',
            Dialog::Delete { .. } | Dialog::Reset(_) => 'y',
        }
    }

    /// The action the dialog confirms.
    fn action(self) -> Action {
        match self {
            Dialog::Quit => Action::Quit,
            Dialog::Delete {
                worktree, force, ..
            } => Action::Delete { worktree, force },
            Dialog::Reset(reset) => Action::ResetBranch(reset),
        }
    }
}

/// The selected row of a pane: its index and its worktree path.
#[derive(Debug, Clone, PartialEq)]
struct Selection {
    index: usize,
    worktree: String,
}

/// The state of the TUI, with no board by default. Boards and keys change it.
#[derive(Default)]
pub struct App {
    board: Option<Board>,
    focus: Pane,
    mine: Option<Selection>,
    reviews: Option<Selection>,
    dialog: Option<Dialog>,
    poll_error: Option<String>,
    action_error: Option<String>,
    notice: Option<String>,
}

impl App {
    /// Shows `board`, keeping the selection of each pane on its worktree.
    pub fn set_board(&mut self, board: Board) {
        self.mine = reselect(self.mine.take(), &board.mine);
        self.reviews = reselect(self.reviews.take(), &board.reviews);
        self.board = Some(board);
    }

    /// The board, or `None` before the first one.
    pub fn board(&self) -> Option<&Board> {
        self.board.as_ref()
    }

    /// The pane with the focus.
    pub fn focus(&self) -> Pane {
        self.focus
    }

    /// The index of the selected row of `pane`, or `None` when the pane has no row.
    pub fn selected(&self, pane: Pane) -> Option<usize> {
        self.selection(pane).map(|selection| selection.index)
    }

    /// The open dialog, if any.
    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    /// The error the footer shows.
    pub fn error(&self) -> Option<&str> {
        self.action_error.as_deref().or(self.poll_error.as_deref())
    }

    /// The notice the footer shows when it has no error.
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// Shows the `outcome` of a finished action. A reset dialog opens only when no dialog is open.
    pub fn set_outcome(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Done => {}
            Outcome::Notice(notice) => self.notice = Some(notice),
            Outcome::ConfirmReset(reset) => {
                if self.dialog.is_none() {
                    self.dialog = Some(Dialog::Reset(reset));
                }
            }
        }
    }

    /// Sets or clears the error of the last poll cycle.
    pub fn set_poll_error(&mut self, error: Option<String>) {
        self.poll_error = error;
    }

    /// Sets the error of a failed key action.
    pub fn set_action_error(&mut self, error: String) {
        self.action_error = Some(error);
    }

    /// Applies `key` and gives the action it asks for.
    pub fn key(&mut self, key: KeyEvent) -> Option<Action> {
        if key.kind != KeyEventKind::Press {
            return None;
        }

        self.poll_error = None;
        self.action_error = None;
        self.notice = None;

        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return Some(Action::Quit);
        }

        match self.dialog.take() {
            Some(dialog) => self.dialog_key(dialog, key.code),
            None => self.board_key(key),
        }
    }

    /// Confirms `dialog` with its confirm key, closes it with `n` or `Esc`, and keeps it open on any other key.
    fn dialog_key(&mut self, dialog: Dialog, code: KeyCode) -> Option<Action> {
        if code == KeyCode::Char(dialog.confirm_key()) {
            return Some(dialog.action());
        }

        if !matches!(code, KeyCode::Char('n') | KeyCode::Esc) {
            self.dialog = Some(dialog);
        }

        None
    }

    fn board_key(&mut self, key: KeyEvent) -> Option<Action> {
        let command = key.modifiers.contains(KeyModifiers::SUPER);

        match key.code {
            KeyCode::Char('r') if command => return Some(Action::RefreshPrs),
            KeyCode::Char('1') => self.focus = Pane::Mine,
            KeyCode::Char('2') => self.focus = Pane::Reviews,
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Char('q') => self.dialog = Some(Dialog::Quit),
            code => return self.row_action(code, command),
        }

        None
    }

    /// The action of the row key `code` on the selected row of the focused pane. `command` is whether ⌘ is held.
    fn row_action(&mut self, code: KeyCode, command: bool) -> Option<Action> {
        let row = self.selected_row()?.clone();
        let worktree = row.worktree.clone();

        match code {
            KeyCode::Char('z') => Some(Action::Open {
                tool: "zed",
                worktree,
            }),
            KeyCode::Char('i') => Some(Action::Open {
                tool: "intellij",
                worktree,
            }),
            KeyCode::Char('g') => Some(Action::Lazygit { worktree }),
            KeyCode::Enter if command => Some(Action::Board { worktree }),
            KeyCode::Char('b') => Some(Action::Board { worktree }),
            KeyCode::Enter => Some(Action::Rex {
                author: row.author.clone(),
                row: Box::new(row),
            }),
            KeyCode::Char('r') => Some(Action::Review {
                author: row.author.clone(),
                row: Box::new(row),
            }),
            KeyCode::Char('R') => Some(Action::CheckBranch {
                worktree,
                branch: row.branch,
            }),
            KeyCode::Char('d') => {
                self.dialog = Some(self.delete_dialog(row));
                None
            }
            KeyCode::Esc if row.marked => row.pr.as_ref().map(|pr| Action::Dismiss {
                worktree,
                number: pr.number,
            }),
            _ => None,
        }
    }

    /// The dialog that deletes `row`. It warns on an unmerged row of the My work pane, and forces the delete after the warning or in the Reviews pane.
    fn delete_dialog(&self, row: Row) -> Dialog {
        let own = self.focus == Pane::Mine;
        let merged = row.stats.as_ref().is_some_and(|stats| stats.merged);
        let unmerged = own && !merged;

        Dialog::Delete {
            worktree: row.worktree,
            branch: row.branch,
            unmerged,
            force: unmerged || !own,
        }
    }

    /// Moves the selection of the focused pane by `delta` rows, stopping at the ends.
    fn move_selection(&mut self, delta: isize) {
        let Some(board) = &self.board else {
            return;
        };

        let selection = match self.focus {
            Pane::Mine => &mut self.mine,
            Pane::Reviews => &mut self.reviews,
        };

        let Some(current) = selection else {
            return;
        };

        let rows = rows(board, self.focus);
        let index = current
            .index
            .saturating_add_signed(delta)
            .min(rows.len() - 1);

        *selection = Some(select(rows, index));
    }

    fn selection(&self, pane: Pane) -> Option<&Selection> {
        match pane {
            Pane::Mine => self.mine.as_ref(),
            Pane::Reviews => self.reviews.as_ref(),
        }
    }

    fn selected_row(&self) -> Option<&Row> {
        let board = self.board.as_ref()?;
        let selection = self.selection(self.focus)?;

        rows(board, self.focus).get(selection.index)
    }
}

fn rows(board: &Board, pane: Pane) -> &[Row] {
    match pane {
        Pane::Mine => &board.mine,
        Pane::Reviews => &board.reviews,
    }
}

/// The selection of row `index` of `rows`.
fn select(rows: &[Row], index: usize) -> Selection {
    Selection {
        index,
        worktree: rows[index].worktree.clone(),
    }
}

/// The selection in `rows` after `previous`.
fn reselect(previous: Option<Selection>, rows: &[Row]) -> Option<Selection> {
    let last = rows.len().checked_sub(1)?;

    let index = match previous {
        Some(previous) => rows
            .iter()
            .position(|row| row.worktree == previous.worktree)
            .unwrap_or(previous.index.min(last)),
        None => 0,
    };

    Some(select(rows, index))
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode::{Char, Down, Enter, Esc, Up};

    use super::*;
    use crate::model::{Ci, Pr, Review, WorktreeStats};

    const USER: &str = "me";

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn command(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::SUPER)
    }

    fn ctrl_c() -> KeyEvent {
        KeyEvent::new(Char('c'), KeyModifiers::CONTROL)
    }

    /// The open PR `number` by `author`.
    fn pr(number: u64, author: &str) -> Pr {
        Pr {
            number,
            title: format!("PR {number}"),
            author: author.to_string(),
            branch: format!("pr-{number}"),
            draft: false,
            ci: Ci::None,
            review: Review::None,
            additions: 0,
            deletions: 0,
            review_requested: false,
        }
    }

    fn worktree(name: &str) -> String {
        format!("/w/{name}")
    }

    /// The unmarked row of the worktree `name` of `o/r` on the branch `name`, with `pr`, authored by its PR author or the user.
    fn row(name: &str, pr: Option<Pr>) -> Row {
        let author = pr
            .as_ref()
            .map_or(USER, |pr| pr.author.as_str())
            .to_string();

        Row {
            worktree: worktree(name),
            org: "o".to_string(),
            repo: "r".to_string(),
            branch: name.to_string(),
            pr,
            author,
            stats: None,
            marked: false,
            rex: false,
        }
    }

    /// A board for tests. Each name in `mine` gets a row without a PR. Each name in `reviews` gets a row with a PR by alice.
    fn board(mine: &[&str], reviews: &[&str]) -> Board {
        Board {
            mine: mine.iter().map(|name| row(name, None)).collect(),
            reviews: reviews
                .iter()
                .zip(1..)
                .map(|(name, number)| row(name, Some(pr(number, "alice"))))
                .collect(),
        }
    }

    fn app(board: Board) -> App {
        let mut app = App::default();
        app.set_board(board);
        app
    }

    fn selected_worktree(app: &App, pane: Pane) -> Option<String> {
        let rows = rows(app.board()?, pane);

        app.selected(pane).map(|index| rows[index].worktree.clone())
    }

    /// Asserts that the row keys and the arrows give no action.
    fn assert_no_row_action(app: &mut App) {
        for code in [
            Char('z'),
            Char('i'),
            Char('g'),
            Char('b'),
            Char('r'),
            Char('R'),
            Char('d'),
            Enter,
            Esc,
            Up,
            Down,
            Char('j'),
            Char('k'),
        ] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
        }

        assert_eq!(app.key(command(Enter)), None);
        assert_eq!(app.dialog(), None);
    }

    /// The unmarked row of `name` in My work, with stats that say whether its work is `merged`.
    fn with_merged(name: &str, merged: bool) -> Row {
        Row {
            stats: Some(WorktreeStats {
                path: worktree(name),
                title: None,
                additions: None,
                deletions: None,
                merged,
            }),
            ..row(name, None)
        }
    }

    /// The reset of `/w/a` from `aaa` to `bbb`.
    fn reset() -> Reset {
        Reset {
            worktree: worktree("a"),
            branch: "a".to_string(),
            upstream: "origin/a".to_string(),
            from: "aaa".to_string(),
            to: "bbb".to_string(),
            target: "bbbfff".to_string(),
        }
    }

    #[test]
    fn focus_starts_on_mine_and_follows_1_and_2() {
        let mut app = app(board(&["a"], &["x"]));

        assert_eq!(app.focus(), Pane::Mine);

        assert_eq!(app.key(press(Char('2'))), None);
        assert_eq!(app.focus(), Pane::Reviews);

        assert_eq!(app.key(press(Char('1'))), None);
        assert_eq!(app.focus(), Pane::Mine);
    }

    #[test]
    fn arrows_move_and_stop_at_the_ends() {
        let mut app = app(board(&["a", "b", "c"], &["x", "y"]));

        assert_eq!(app.selected(Pane::Mine), Some(0));
        app.key(press(Up));
        assert_eq!(app.selected(Pane::Mine), Some(0));

        app.key(press(Down));
        assert_eq!(app.selected(Pane::Mine), Some(1));

        app.key(press(Down));
        app.key(press(Down));
        assert_eq!(app.selected(Pane::Mine), Some(2));

        app.key(press(Up));
        assert_eq!(app.selected(Pane::Mine), Some(1));

        app.key(press(Char('2')));
        app.key(press(Down));
        assert_eq!(app.selected(Pane::Reviews), Some(1));
        assert_eq!(app.selected(Pane::Mine), Some(1));
    }

    #[test]
    fn j_and_k_move_like_the_arrows() {
        let mut app = app(board(&["a", "b", "c"], &[]));

        app.key(press(Char('j')));
        app.key(press(Char('j')));
        app.key(press(Char('j')));
        assert_eq!(app.selected(Pane::Mine), Some(2));

        app.key(press(Char('k')));
        assert_eq!(app.selected(Pane::Mine), Some(1));

        app.key(press(Char('k')));
        app.key(press(Char('k')));
        assert_eq!(app.selected(Pane::Mine), Some(0));
    }

    #[test]
    fn the_selection_follows_its_worktree_across_boards() {
        let mut app = app(board(&["b", "c"], &["x", "y", "z"]));
        app.key(press(Down));
        app.key(press(Char('2')));
        app.key(press(Down));

        app.set_board(board(&["a", "b", "c"], &["y", "z"]));

        assert_eq!(app.selected(Pane::Mine), Some(2));
        assert_eq!(selected_worktree(&app, Pane::Mine), Some(worktree("c")));
        assert_eq!(app.selected(Pane::Reviews), Some(0));
        assert_eq!(selected_worktree(&app, Pane::Reviews), Some(worktree("y")));
    }

    #[test]
    fn a_vanished_row_gives_the_selection_to_the_row_in_its_place() {
        let mut app = app(board(&["a", "b", "c"], &[]));
        app.key(press(Down));

        app.set_board(board(&["a", "c"], &[]));
        assert_eq!(selected_worktree(&app, Pane::Mine), Some(worktree("c")));

        app.set_board(board(&["a", "b", "c"], &[]));
        assert_eq!(selected_worktree(&app, Pane::Mine), Some(worktree("c")));
    }

    #[test]
    fn a_vanished_last_row_moves_the_selection_to_the_new_last_row() {
        let mut app = app(board(&["a", "b", "c"], &[]));
        app.key(press(Down));
        app.key(press(Down));

        app.set_board(board(&["a", "b"], &[]));

        assert_eq!(app.selected(Pane::Mine), Some(1));
        assert_eq!(
            app.key(press(Char('z'))),
            Some(Action::Open {
                tool: "zed",
                worktree: worktree("b"),
            })
        );

        app.set_board(board(&["a"], &[]));

        assert_eq!(app.selected(Pane::Mine), Some(0));

        app.set_board(board(&[], &[]));

        assert_eq!(app.selected(Pane::Mine), None);
        assert_eq!(app.key(press(Char('z'))), None);
    }

    #[test]
    fn an_empty_pane_has_no_selection_and_row_keys_do_nothing() {
        let mut app = App::default();

        assert_eq!(app.board(), None);
        assert_eq!(app.selected(Pane::Mine), None);
        assert_no_row_action(&mut app);

        app.set_board(board(&["a"], &[]));
        app.key(press(Char('2')));

        assert_eq!(app.selected(Pane::Reviews), None);
        assert_no_row_action(&mut app);
        assert_eq!(app.selected(Pane::Reviews), None);

        app.set_board(board(&["a"], &["x", "y"]));

        assert_eq!(app.selected(Pane::Reviews), Some(0));
    }

    #[test]
    fn row_keys_give_their_actions() {
        let mine = row("a", None);
        let review = row("b", Some(pr(7, "alice")));
        let mut app = app(Board {
            mine: vec![mine.clone()],
            reviews: vec![review.clone()],
        });

        assert_eq!(
            app.key(press(Char('z'))),
            Some(Action::Open {
                tool: "zed",
                worktree: worktree("a"),
            })
        );
        assert_eq!(
            app.key(press(Char('i'))),
            Some(Action::Open {
                tool: "intellij",
                worktree: worktree("a"),
            })
        );
        assert_eq!(
            app.key(press(Char('g'))),
            Some(Action::Lazygit {
                worktree: worktree("a"),
            })
        );
        assert_eq!(
            app.key(press(Char('b'))),
            Some(Action::Board {
                worktree: worktree("a"),
            })
        );
        assert_eq!(
            app.key(command(Enter)),
            Some(Action::Board {
                worktree: worktree("a"),
            })
        );
        assert_eq!(
            app.key(press(Enter)),
            Some(Action::Rex {
                author: USER.to_string(),
                row: Box::new(mine.clone()),
            })
        );
        assert_eq!(
            app.key(press(Char('r'))),
            Some(Action::Review {
                author: USER.to_string(),
                row: Box::new(mine),
            })
        );
        assert_eq!(
            app.key(press(Char('R'))),
            Some(Action::CheckBranch {
                worktree: worktree("a"),
                branch: "a".to_string(),
            })
        );

        app.key(press(Char('2')));

        assert_eq!(
            app.key(press(Char('z'))),
            Some(Action::Open {
                tool: "zed",
                worktree: worktree("b"),
            })
        );
        assert_eq!(
            app.key(press(Char('i'))),
            Some(Action::Open {
                tool: "intellij",
                worktree: worktree("b"),
            })
        );
        assert_eq!(
            app.key(press(Char('g'))),
            Some(Action::Lazygit {
                worktree: worktree("b"),
            })
        );
        assert_eq!(
            app.key(press(Char('b'))),
            Some(Action::Board {
                worktree: worktree("b"),
            })
        );
        assert_eq!(
            app.key(press(Enter)),
            Some(Action::Rex {
                author: "alice".to_string(),
                row: Box::new(review.clone()),
            })
        );
        assert_eq!(
            app.key(press(Char('r'))),
            Some(Action::Review {
                author: "alice".to_string(),
                row: Box::new(review),
            })
        );
    }

    #[test]
    fn command_r_refreshes_the_prs() {
        let mut app = app(board(&[], &[]));

        assert_eq!(app.key(command(Char('r'))), Some(Action::RefreshPrs));
        assert_eq!(app.key(press(Char('r'))), None);
    }

    #[test]
    fn d_on_my_unmerged_worktree_warns_and_forces() {
        let mut app = app(Board {
            mine: vec![with_merged("a", false), row("b", None)],
            reviews: vec![],
        });

        for name in ["a", "b"] {
            assert_eq!(app.key(press(Char('d'))), None);
            assert_eq!(
                app.dialog(),
                Some(&Dialog::Delete {
                    worktree: worktree(name),
                    branch: name.to_string(),
                    unmerged: true,
                    force: true,
                }),
                "{name}"
            );

            app.key(press(Esc));
            app.key(press(Down));
        }
    }

    #[test]
    fn d_on_my_merged_worktree_neither_warns_nor_forces() {
        let mut app = app(Board {
            mine: vec![with_merged("a", true)],
            reviews: vec![],
        });

        app.key(press(Char('d')));

        assert_eq!(
            app.dialog(),
            Some(&Dialog::Delete {
                worktree: worktree("a"),
                branch: "a".to_string(),
                unmerged: false,
                force: false,
            })
        );
        assert_eq!(
            app.key(press(Char('y'))),
            Some(Action::Delete {
                worktree: worktree("a"),
                force: false,
            })
        );
        assert_eq!(app.dialog(), None);
    }

    #[test]
    fn d_on_a_review_forces_without_a_warning() {
        let mut app = app(board(&[], &["x"]));
        app.key(press(Char('2')));

        app.key(press(Char('d')));

        assert_eq!(
            app.dialog(),
            Some(&Dialog::Delete {
                worktree: worktree("x"),
                branch: "x".to_string(),
                unmerged: false,
                force: true,
            })
        );
        assert_eq!(
            app.key(press(Char('y'))),
            Some(Action::Delete {
                worktree: worktree("x"),
                force: true,
            })
        );
    }

    #[test]
    fn a_reset_outcome_opens_its_dialog_and_y_resets() {
        let mut app = app(board(&["a"], &[]));

        app.set_outcome(Outcome::ConfirmReset(reset()));

        assert_eq!(app.dialog(), Some(&Dialog::Reset(reset())));
        assert_eq!(app.key(press(Char('q'))), None);
        assert_eq!(
            app.key(press(Char('y'))),
            Some(Action::ResetBranch(reset()))
        );
        assert_eq!(app.dialog(), None);
    }

    #[test]
    fn a_reset_outcome_keeps_an_open_dialog() {
        let mut app = app(board(&["a"], &[]));
        app.key(press(Char('q')));

        app.set_outcome(Outcome::ConfirmReset(reset()));

        assert_eq!(app.dialog(), Some(&Dialog::Quit));
    }

    #[test]
    fn a_notice_shows_until_the_next_key() {
        let mut app = app(board(&["a"], &[]));

        app.set_outcome(Outcome::Done);
        assert_eq!(app.notice(), None);

        app.set_outcome(Outcome::Notice("Already up to date".to_string()));
        assert_eq!(app.notice(), Some("Already up to date"));

        app.key(press(Char('x')));
        assert_eq!(app.notice(), None);
    }

    #[test]
    fn esc_dismisses_only_a_marked_row() {
        let marked = Row {
            marked: true,
            ..row("a", Some(pr(1, USER)))
        };
        let marked_without_pr = Row {
            marked: true,
            ..row("b", None)
        };
        let unmarked = row("c", Some(pr(3, USER)));
        let review = Row {
            marked: true,
            ..row("x", Some(pr(4, "alice")))
        };
        let mut app = app(Board {
            mine: vec![marked, marked_without_pr, unmarked],
            reviews: vec![review],
        });

        assert_eq!(
            app.key(press(Esc)),
            Some(Action::Dismiss {
                worktree: worktree("a"),
                number: 1,
            })
        );

        app.key(press(Down));
        assert_eq!(app.key(press(Esc)), None);

        app.key(press(Down));
        assert_eq!(app.key(press(Esc)), None);

        app.key(press(Char('2')));
        assert_eq!(
            app.key(press(Esc)),
            Some(Action::Dismiss {
                worktree: worktree("x"),
                number: 4,
            })
        );
    }

    #[test]
    fn q_asks_and_q_again_quits() {
        let mut app = app(board(&["a"], &[]));

        assert_eq!(app.dialog(), None);

        assert_eq!(app.key(press(Char('q'))), None);
        assert_eq!(app.dialog(), Some(&Dialog::Quit));

        assert_eq!(app.key(press(Char('y'))), None);
        assert_eq!(app.key(press(Char('q'))), Some(Action::Quit));
    }

    #[test]
    fn n_or_esc_cancels_and_other_keys_are_ignored_in_the_dialog() {
        let marked = Row {
            marked: true,
            ..row("a", Some(pr(1, USER)))
        };
        let mut app = app(Board {
            mine: vec![marked, row("b", None)],
            reviews: vec![],
        });
        app.key(press(Char('q')));

        for code in [Char('z'), Enter, Char('r'), Char('d'), Char('2'), Down] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
            assert_eq!(app.dialog(), Some(&Dialog::Quit));
        }

        assert_eq!(app.focus(), Pane::Mine);
        assert_eq!(app.selected(Pane::Mine), Some(0));

        assert_eq!(app.key(press(Char('n'))), None);
        assert_eq!(app.dialog(), None);

        app.key(press(Char('d')));

        assert_eq!(app.key(press(Esc)), None);
        assert_eq!(app.dialog(), None);
    }

    #[test]
    fn ctrl_c_quits_from_the_dialog_and_the_board() {
        let mut app = App::default();

        assert_eq!(app.key(ctrl_c()), Some(Action::Quit));

        app.set_board(board(&["a"], &[]));

        assert_eq!(app.key(ctrl_c()), Some(Action::Quit));

        app.key(press(Char('q')));

        assert_eq!(app.key(ctrl_c()), Some(Action::Quit));
    }

    #[test]
    fn a_key_clears_the_error() {
        let mut app = app(board(&["a"], &[]));
        app.set_action_error("Cannot run zed".to_string());

        assert_eq!(app.error(), Some("Cannot run zed"));

        app.key(press(Char('x')));

        assert_eq!(app.error(), None);

        app.set_poll_error(Some("down".to_string()));
        app.key(press(Char('x')));

        assert_eq!(app.error(), None);

        app.key(press(Char('q')));
        app.set_action_error("Cannot run zed".to_string());
        app.key(press(Char('x')));

        assert_eq!(app.error(), None);
    }

    #[test]
    fn the_action_error_shows_before_the_poll_error() {
        let mut app = app(board(&["a"], &[]));
        app.set_poll_error(Some("down".to_string()));
        app.set_action_error("Cannot run zed".to_string());

        assert_eq!(app.error(), Some("Cannot run zed"));

        app.set_poll_error(None);

        assert_eq!(app.error(), Some("Cannot run zed"));

        app.key(press(Char('x')));
        app.set_poll_error(Some("down".to_string()));

        assert_eq!(app.error(), Some("down"));
    }

    #[test]
    fn release_and_repeat_events_are_ignored() {
        let mut app = app(board(&["a", "b"], &[]));
        app.set_action_error("boom".to_string());

        for kind in [KeyEventKind::Release, KeyEventKind::Repeat] {
            for code in [Char('q'), Char('z'), Down] {
                let key = KeyEvent::new_with_kind(code, KeyModifiers::NONE, kind);
                assert_eq!(app.key(key), None, "{code:?} {kind:?}");
            }

            let ctrl_c = KeyEvent::new_with_kind(Char('c'), KeyModifiers::CONTROL, kind);
            assert_eq!(app.key(ctrl_c), None, "{kind:?}");
        }

        assert_eq!(app.dialog(), None);
        assert_eq!(app.selected(Pane::Mine), Some(0));
        assert_eq!(app.error(), Some("boom"));
    }
}
