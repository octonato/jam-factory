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

use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::Position;

use crate::board::{Board, Item, RepoRow, Row};
use crate::branch::Reset;
use crate::filter::{Filter, Typed, pr_matches, row_matches};
use crate::help::Help;
use crate::hidden::Hidden;
use crate::model::Pr;
use crate::rex;
use crate::ui::Hits;

/// The longest time between two clicks on the same line that make a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// A pane of the TUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pane {
    /// The Worktrees pane.
    #[default]
    Worktrees,
    /// The Repos pane.
    Repos,
    /// The PRs pane.
    Prs,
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
    /// Opens a Rex floating shell labelled `label` in `folder`.
    Float { label: String, folder: String },
    /// Opens the Rex session of `row`, labelled with `author`.
    Rex { author: String, row: Box<Row> },
    /// Runs `claude /jam:review` in a new tab of the Rex session of `row`, labelled with `author`.
    Review { author: String, row: Box<Row> },
    /// Opens `worktree` in Jam Board Desktop.
    Board { worktree: String },
    /// Opens the worktree page of `worktree` in the browser.
    Page { worktree: String },
    /// Opens `url` in the browser.
    Browse { url: String },
    /// Dismisses the mark of the PR `number` in `worktree`.
    Dismiss { worktree: String, number: u64 },
    /// Marks the new PRs of the main checkout `main` as seen.
    Seen { main: String },
    /// Removes `worktree` and its branch. With `force`, it removes an unmerged worktree too.
    Delete { worktree: String, force: bool },
    /// Fetches the upstream of `branch` in `worktree` and compares the branch with it.
    CheckBranch { worktree: String, branch: String },
    /// Resets a branch to its upstream.
    ResetBranch(Reset),
    /// Checks out `pr` of the main checkout `main` of `org/repo` and opens its Rex session. With `review`, it runs `claude /jam:review` in it.
    Checkout {
        main: String,
        org: String,
        repo: String,
        pr: Box<Pr>,
        review: bool,
    },
    /// Creates a worktree.
    NewWorktree(NewWorktree),
    /// Lists the PRs of every repo now.
    RefreshPrs,
    /// Lists the PRs of the main checkout `main` now.
    ListPrs { main: String },
    /// Saves the hidden worktrees.
    SaveHidden(Hidden),
    /// Quits the TUI.
    Quit,
}

/// The worktree `name` to create in the main checkout `main` of `org/repo`.
#[derive(Debug, Clone, PartialEq)]
pub struct NewWorktree {
    pub main: String,
    pub org: String,
    pub repo: String,
    pub name: String,
}

/// What a finished action asks the TUI to show.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Nothing.
    Done,
    /// The path of a deleted worktree.
    Deleted(String),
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
    /// Asks for the name of a new worktree.
    NewWorktree(NewWorktree),
}

impl Dialog {
    /// The key that confirms the dialog, or `None` for the dialog that takes a name.
    pub fn confirm_key(&self) -> Option<char> {
        match self {
            Dialog::Quit => Some('q'),
            Dialog::Delete { .. } | Dialog::Reset(_) => Some('y'),
            Dialog::NewWorktree(_) => None,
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
            Dialog::NewWorktree(new) => Action::NewWorktree(new),
        }
    }
}

/// The state of the PRs pane.
#[derive(Debug, Clone, PartialEq, Default)]
struct PrsPane {
    /// The main checkout of the repo the pane showed last.
    main: Option<String>,
    /// The index among the shown PRs and the number of the selected PR, or `None` without shown PRs.
    selected: Option<(usize, u64)>,
    filter: Option<Filter>,
}

/// The selected line of a pane: its index and its path.
#[derive(Debug, Clone, PartialEq)]
struct Selection {
    index: usize,
    path: String,
}

/// The state of the TUI, with no board by default. Boards and keys change it.
#[derive(Default)]
pub struct App {
    /// The GitHub user.
    user: String,
    board: Option<Board>,
    focus: Pane,
    worktrees: Option<Selection>,
    repos: Option<Selection>,
    dialog: Option<Dialog>,
    prs: PrsPane,
    help: Option<Help>,
    /// The height of the last drawn frame.
    height: u16,
    poll_error: Option<String>,
    action_error: Option<String>,
    notice: Option<String>,
    hidden: Hidden,
    worktree_filter: Option<Filter>,
    /// Where the panes sat in the last drawn frame.
    hits: Hits,
    /// The pane, the line and the time of the last click on a line.
    last_click: Option<(Pane, usize, Instant)>,
}

impl App {
    /// The state of the TUI of the GitHub user `user`, with the `hidden` worktrees and no board.
    pub fn new(user: String, hidden: Hidden) -> App {
        App {
            user,
            hidden,
            ..App::default()
        }
    }

    /// Shows `board`, keeping the selection of each pane on its line and the selection of the PRs pane on its PR.
    pub fn set_board(&mut self, board: Board) {
        self.board = Some(board);
        self.reselect_panes();
    }

    /// The board, or `None` before the first one.
    pub fn board(&self) -> Option<&Board> {
        self.board.as_ref()
    }

    /// The hidden worktrees.
    pub fn hidden(&self) -> &Hidden {
        &self.hidden
    }

    /// The filter of the Worktrees pane, if any.
    pub fn worktree_filter(&self) -> Option<&Filter> {
        self.worktree_filter.as_ref()
    }

    /// The filter of the PRs pane, if any.
    pub fn prs_filter(&self) -> Option<&Filter> {
        self.prs.filter.as_ref()
    }

    /// The repo the PRs pane shows: the selected repo of the Repos pane.
    pub fn selected_repo(&self) -> Option<&RepoRow> {
        let main = &self.repos.as_ref()?.path;

        self.board.as_ref()?.repo(main)
    }

    /// The PRs the PRs pane shows: the open PRs of the selected repo that no worktree holds and its filter matches.
    pub fn shown_prs(&self) -> Vec<&Pr> {
        self.selected_repo()
            .map_or_else(Vec::new, |repo| shown_prs(repo, self.prs.filter.as_ref()))
    }

    /// The lines of `pane`, empty before the first board and for the PRs pane.
    pub fn items(&self, pane: Pane) -> Vec<Item<'_>> {
        self.board.as_ref().map_or_else(Vec::new, |board| {
            items(board, pane, &self.hidden, self.worktree_filter.as_ref())
        })
    }

    /// The pane with the focus.
    pub fn focus(&self) -> Pane {
        self.focus
    }

    /// The index of the selected row of `pane`, or `None` when the pane has no row.
    pub fn selected(&self, pane: Pane) -> Option<usize> {
        match pane {
            Pane::Prs => self.prs.selected.map(|(index, _)| index),
            pane => self.selection(pane).map(|selection| selection.index),
        }
    }

    /// The selected line of the focused pane.
    pub fn selected_item(&self) -> Option<Item<'_>> {
        let selection = self.selection(self.focus)?;

        self.items(self.focus).get(selection.index).copied()
    }

    /// The open dialog, if any.
    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    /// The open help page, if any.
    pub fn help(&self) -> Option<Help> {
        self.help
    }

    /// Sets the height of the last drawn frame.
    pub fn set_height(&mut self, height: u16) {
        self.height = height;
    }

    /// Sets where the panes sat in the last drawn frame.
    pub fn set_hits(&mut self, hits: Hits) {
        self.hits = hits;
    }

    /// Applies a left click at `column` and `row` made at `now`. It focuses the pane under the click and selects the line.
    /// A second click on the same line of the Worktrees or Repos pane within `DOUBLE_CLICK` gives the action of `Enter`.
    /// Clicks do nothing while the help page, a dialog or a filter in typing mode is open.
    pub fn click(&mut self, column: u16, row: u16, now: Instant) -> Option<Action> {
        if self.help.is_some() || self.dialog.is_some() || self.typing() {
            return None;
        }

        self.poll_error = None;
        self.action_error = None;
        self.notice = None;

        let position = Position::new(column, row);
        let pane = [Pane::Worktrees, Pane::Repos, Pane::Prs]
            .into_iter()
            .find(|pane| self.hits.pane(*pane).area.contains(position))?;

        self.focus = pane;

        let hit = *self.hits.pane(pane);
        let index = hit
            .rows
            .contains(position)
            .then(|| hit.offset + usize::from(row - hit.rows.y));

        if pane == Pane::Prs {
            self.last_click = None;
            self.select_pr(index);

            return None;
        }

        let board = self.board.as_ref()?;
        let items = items(board, pane, &self.hidden, self.worktree_filter.as_ref());

        let Some(index) = index.filter(|index| *index < items.len()) else {
            self.last_click = None;

            return None;
        };

        let selection = select(&items, index);

        match pane {
            Pane::Worktrees => self.worktrees = Some(selection),
            Pane::Repos => self.repos = Some(selection),
            Pane::Prs => {}
        }

        self.reselect_prs_pane();

        let double = self.last_click.is_some_and(|(last_pane, last_index, at)| {
            last_pane == pane && last_index == index && now.duration_since(at) <= DOUBLE_CLICK
        });

        if !double {
            self.last_click = Some((pane, index, now));

            return None;
        }

        self.last_click = None;

        self.item_action(KeyCode::Enter, KeyModifiers::NONE)
    }

    /// The error the footer shows.
    pub fn error(&self) -> Option<&str> {
        self.action_error.as_deref().or(self.poll_error.as_deref())
    }

    /// The notice the footer shows when it has no error.
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// Shows the `outcome` of a finished action. A reset dialog opens only when no dialog is open and no filter is in typing mode.
    pub fn set_outcome(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Done | Outcome::Deleted(_) => {}
            Outcome::Notice(notice) => self.notice = Some(notice),
            Outcome::ConfirmReset(reset) => {
                if self.dialog.is_none() && !self.typing() {
                    self.dialog = Some(Dialog::Reset(reset));
                }
            }
        }
    }

    /// Whether the Worktrees pane filter or the PRs pane filter is in typing mode.
    fn typing(&self) -> bool {
        let typing = |filter: Option<&Filter>| filter.is_some_and(|filter| filter.typing);

        typing(self.worktree_filter.as_ref()) || typing(self.prs.filter.as_ref())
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

        if let Some(help) = self.help.take() {
            self.help_key(help, key.code);

            return None;
        }

        if let Some(dialog) = self.dialog.take() {
            return self.dialog_key(dialog, key.code);
        }

        self.board_key(key)
    }

    /// Scrolls `help` with the arrows, `j` and `k`, closes it with `Esc`, and keeps it open on any other key.
    fn help_key(&mut self, mut help: Help, code: KeyCode) {
        let delta = match code {
            KeyCode::Esc => return,
            KeyCode::Up | KeyCode::Char('k') => -1,
            KeyCode::Down | KeyCode::Char('j') => 1,
            _ => 0,
        };

        help.scroll(delta, self.height);
        self.help = Some(help);
    }

    /// Confirms `dialog` with its confirm key, closes it with `n` or `Esc`, and keeps it open on any other key.
    fn dialog_key(&mut self, dialog: Dialog, code: KeyCode) -> Option<Action> {
        if let Dialog::NewWorktree(new) = dialog {
            return self.name_key(new, code);
        }

        if let KeyCode::Char(key) = code
            && dialog.confirm_key() == Some(key)
        {
            return Some(dialog.action());
        }

        if !matches!(code, KeyCode::Char('n') | KeyCode::Esc) {
            self.dialog = Some(dialog);
        }

        None
    }

    /// Edits the name of `new` with `code`. `Enter` creates the worktree when the name is not blank, and `Esc` closes the dialog.
    fn name_key(&mut self, mut new: NewWorktree, code: KeyCode) -> Option<Action> {
        match code {
            KeyCode::Enter if !new.name.trim().is_empty() => {
                new.name = new.name.trim().to_string();

                return Some(Action::NewWorktree(new));
            }
            KeyCode::Esc => return None,
            KeyCode::Backspace => {
                new.name.pop();
            }
            KeyCode::Char(char) => new.name.push(char),
            _ => {}
        }

        self.dialog = Some(Dialog::NewWorktree(new));

        None
    }

    fn board_key(&mut self, key: KeyEvent) -> Option<Action> {
        if self
            .worktree_filter
            .as_ref()
            .is_some_and(|filter| filter.typing)
        {
            return self.worktree_filter_key(key);
        }

        if self.prs.filter.as_ref().is_some_and(|filter| filter.typing) {
            return self.prs_filter_key(key);
        }

        let command = key.modifiers.contains(KeyModifiers::SUPER);
        let worktrees = self.focus == Pane::Worktrees;
        let prs = self.focus == Pane::Prs;

        match key.code {
            KeyCode::Char('r') if command => return Some(Action::RefreshPrs),
            KeyCode::Char('1') => self.focus = Pane::Worktrees,
            KeyCode::Char('2') => self.focus = Pane::Repos,
            KeyCode::Char('3') => self.focus = Pane::Prs,
            KeyCode::Char('H') => {
                self.hidden.toggle_shown();
                self.reselect_panes();
            }
            KeyCode::Char('/') if worktrees => {
                self.worktree_filter
                    .get_or_insert_with(Filter::typing)
                    .typing = true;
                self.reselect_panes();
            }
            KeyCode::Char('/') if prs => {
                self.prs.filter.get_or_insert_with(Filter::typing).typing = true;
                self.reselect_prs_pane();
            }
            KeyCode::Esc if worktrees && self.worktree_filter.is_some() => {
                self.worktree_filter = None;
                self.reselect_panes();
            }
            KeyCode::Esc if prs && self.prs.filter.is_some() => {
                self.prs.filter = None;
                self.reselect_prs_pane();
            }
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Char('q') => self.dialog = Some(Dialog::Quit),
            KeyCode::Char('?') => self.help = Some(Help::default()),
            code if prs => return self.selected_pr_action(code),
            code => return self.item_action(code, key.modifiers),
        }

        None
    }

    /// Applies `key` to the Worktrees pane filter in typing mode.
    fn worktree_filter_key(&mut self, key: KeyEvent) -> Option<Action> {
        let mut filter = self.worktree_filter.take()?;
        let typed = filter.type_key(key);

        if typed != Typed::Removed {
            self.worktree_filter = Some(filter);
        }

        self.reselect_panes();

        if let Typed::Moved(delta) = typed {
            self.move_selection(delta);
        }

        None
    }

    /// Applies `key` to the PRs pane filter in typing mode.
    fn prs_filter_key(&mut self, key: KeyEvent) -> Option<Action> {
        let delta = type_filter(&mut self.prs.filter, key);

        self.reselect_prs_pane();
        self.move_selection(delta);

        None
    }

    /// The action of `code` on the selected PR of the PRs pane: `c` checks it out, `r` checks it out and reviews it,
    /// and `o` opens it on GitHub.
    fn selected_pr_action(&self, code: KeyCode) -> Option<Action> {
        let repo = self.selected_repo()?;
        let index = self.selected(Pane::Prs)?;
        let prs = self.shown_prs();
        let pr = prs.get(index)?;

        match code {
            KeyCode::Char(key @ ('c' | 'r')) => Some(checkout(repo, pr, key == 'r')),
            KeyCode::Char('o') => Some(Action::Browse {
                url: repo.pr_url(pr.number),
            }),
            _ => None,
        }
    }

    /// The action of `code` with `modifiers` on the selected line of the focused pane.
    fn item_action(&mut self, code: KeyCode, modifiers: KeyModifiers) -> Option<Action> {
        match self.selected_item()? {
            Item::Main(repo) => {
                let repo = repo.clone();

                self.main_action(&repo, code, modifiers)
            }
            Item::Worktree(row) => {
                let row = row.clone();

                self.row_action(row, code, modifiers)
            }
        }
    }

    /// Applies `code` with `modifiers` on the main line of `repo`: `Enter` selects the repo in the Repos pane, lists its PRs and focuses the PRs pane,
    /// `Esc` in the Repos pane dismisses its new PR mark, `t` asks for the name of a new worktree,
    /// `f` opens a Rex floating shell in the main checkout, and `o` opens the repo on GitHub.
    fn main_action(
        &mut self,
        repo: &RepoRow,
        code: KeyCode,
        modifiers: KeyModifiers,
    ) -> Option<Action> {
        match code {
            KeyCode::Char('o') if modifiers.is_empty() => {
                return Some(Action::Browse {
                    url: repo.github_url(),
                });
            }
            KeyCode::Enter if modifiers.is_empty() => {
                self.select_repo(&repo.main);
                self.focus = Pane::Prs;

                return Some(Action::ListPrs {
                    main: repo.main.clone(),
                });
            }
            KeyCode::Esc if self.focus == Pane::Repos && !repo.new_prs.is_empty() => {
                return Some(Action::Seen {
                    main: repo.main.clone(),
                });
            }
            KeyCode::Char('f') => {
                return Some(Action::Float {
                    label: repo.repo.clone(),
                    folder: repo.main.clone(),
                });
            }
            KeyCode::Char('t') => {
                self.dialog = Some(Dialog::NewWorktree(NewWorktree {
                    main: repo.main.clone(),
                    org: repo.org.clone(),
                    repo: repo.repo.clone(),
                    name: String::new(),
                }));
            }
            _ => {}
        }

        None
    }

    /// The action of the row key `code` with `modifiers` on `row`.
    fn row_action(&mut self, row: Row, code: KeyCode, modifiers: KeyModifiers) -> Option<Action> {
        let worktree = row.worktree.clone();
        let command = modifiers.contains(KeyModifiers::SUPER);
        let option = modifiers.contains(KeyModifiers::ALT);

        match code {
            KeyCode::Char('e') => Some(Action::Open {
                tool: "zed",
                worktree,
            }),
            KeyCode::Char('i') => Some(Action::Open {
                tool: "intellij",
                worktree,
            }),
            KeyCode::Char('g') => Some(Action::Lazygit { worktree }),
            KeyCode::Char('f') => Some(Action::Float {
                label: rex::last_segment(&row.branch).to_string(),
                folder: worktree,
            }),
            KeyCode::Char('o') if command => self.pr_action(&row),
            KeyCode::Char('o') if option => Some(Action::Page { worktree }),
            KeyCode::Char('o') => Some(Action::Board { worktree }),
            KeyCode::Enter if command => Some(Action::Board { worktree }),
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
            KeyCode::Char('h') => {
                self.hidden.toggle(&worktree);
                self.reselect_panes();

                Some(Action::SaveHidden(self.hidden.clone()))
            }
            KeyCode::Esc if row.marked => row.pr.as_ref().map(|pr| Action::Dismiss {
                worktree,
                number: pr.number,
            }),
            _ => None,
        }
    }

    /// The action that opens the open PR of `row` on GitHub. Without one, it shows a notice and gives no action.
    fn pr_action(&mut self, row: &Row) -> Option<Action> {
        let Some(pr) = &row.pr else {
            self.notice = Some(format!("{} has no open PR", row.branch));

            return None;
        };

        let repo = self.board.as_ref()?.repo(&row.main)?;

        Some(Action::Browse {
            url: repo.pr_url(pr.number),
        })
    }

    /// The dialog that deletes `row`. It warns on my unmerged row, and forces the delete after the warning or on someone else's row.
    fn delete_dialog(&self, row: Row) -> Dialog {
        let own = row.author == self.user;
        let merged = row.stats.as_ref().is_some_and(|stats| stats.merged);
        let unmerged = own && !merged;

        Dialog::Delete {
            worktree: row.worktree,
            branch: row.branch,
            unmerged,
            force: unmerged || !own,
        }
    }

    /// Keeps the selection of each pane on its line, else on the line in its place.
    fn reselect_panes(&mut self) {
        let Some(board) = &self.board else {
            return;
        };

        let filter = self.worktree_filter.as_ref();

        self.worktrees = reselect(
            self.worktrees.take(),
            &items(board, Pane::Worktrees, &self.hidden, filter),
        );
        self.repos = reselect(
            self.repos.take(),
            &items(board, Pane::Repos, &self.hidden, filter),
        );

        self.reselect_prs_pane();
    }

    /// Keeps the selection of the PRs pane on its PR, else on the PR in its place. On another repo, it selects the first PR.
    fn reselect_prs_pane(&mut self) {
        let main = self.repos.as_ref().map(|repos| repos.path.clone());
        let previous = self.prs.selected.filter(|_| main == self.prs.main);
        let selected = reselect_pr(previous, &self.shown_prs());

        self.prs.main = main;
        self.prs.selected = selected;
    }

    /// Selects the line of the main checkout `main` in the Repos pane.
    fn select_repo(&mut self, main: &str) {
        let Some(board) = &self.board else {
            return;
        };

        let items = items(board, Pane::Repos, &self.hidden, None);

        if let Some(index) = items.iter().position(|item| item.path() == main) {
            self.repos = Some(select(&items, index));
        }

        self.reselect_prs_pane();
    }

    /// Selects the PR at `index` of the PRs pane. Without a PR there, the selection stays.
    fn select_pr(&mut self, index: Option<usize>) {
        let number = index.and_then(|index| self.shown_prs().get(index).map(|pr| pr.number));

        if let Some(selected) = index.zip(number) {
            self.prs.selected = Some(selected);
        }
    }

    /// Moves the selection of the focused pane by `delta` lines, stopping at the ends.
    fn move_selection(&mut self, delta: isize) {
        let Some(board) = &self.board else {
            return;
        };

        let selection = match self.focus {
            Pane::Worktrees => &mut self.worktrees,
            Pane::Repos => &mut self.repos,
            Pane::Prs => {
                let selected = move_pr(self.prs.selected, &self.shown_prs(), delta);
                self.prs.selected = selected;

                return;
            }
        };

        let Some(current) = selection else {
            return;
        };

        let items = items(
            board,
            self.focus,
            &self.hidden,
            self.worktree_filter.as_ref(),
        );
        let index = current
            .index
            .saturating_add_signed(delta)
            .min(items.len() - 1);

        *selection = Some(select(&items, index));

        self.reselect_prs_pane();
    }

    fn selection(&self, pane: Pane) -> Option<&Selection> {
        match pane {
            Pane::Worktrees => self.worktrees.as_ref(),
            Pane::Repos => self.repos.as_ref(),
            Pane::Prs => None,
        }
    }
}

/// The lines of `pane` in `board`, without the worktrees `hidden` leaves out or `filter` does not match. The PRs pane has none.
fn items<'a>(
    board: &'a Board,
    pane: Pane,
    hidden: &Hidden,
    filter: Option<&Filter>,
) -> Vec<Item<'a>> {
    let visible = |row: &Row| {
        !hidden.hides(&row.worktree) && filter.is_none_or(|filter| row_matches(row, &filter.query))
    };

    match pane {
        Pane::Worktrees => board.items(&board.worktrees, visible),
        Pane::Repos => board.repos.iter().map(Item::Main).collect(),
        Pane::Prs => Vec::new(),
    }
}

/// The open PRs of `repo`, empty before the first listing.
pub fn repo_prs(repo: &RepoRow) -> &[Pr] {
    repo.prs.as_deref().unwrap_or_default()
}

/// The open PRs of `repo` that no worktree holds and `filter` matches.
fn shown_prs<'a>(repo: &'a RepoRow, filter: Option<&Filter>) -> Vec<&'a Pr> {
    repo_prs(repo)
        .iter()
        .filter(|pr| !repo.branches.contains(&pr.branch))
        .filter(|pr| filter.is_none_or(|filter| pr_matches(pr, &filter.query)))
        .collect()
}

/// Applies `key` to `filter` in typing mode, drops the filter when the key removes it, and gives the lines the selection moves by.
fn type_filter(filter: &mut Option<Filter>, key: KeyEvent) -> isize {
    let Some(current) = filter else {
        return 0;
    };

    match current.type_key(key) {
        Typed::Kept => 0,
        Typed::Moved(delta) => delta,
        Typed::Removed => {
            *filter = None;
            0
        }
    }
}

/// The action that checks out `pr` of `repo`, and reviews it with `review`.
fn checkout(repo: &RepoRow, pr: &Pr, review: bool) -> Action {
    Action::Checkout {
        main: repo.main.clone(),
        org: repo.org.clone(),
        repo: repo.repo.clone(),
        pr: Box::new(pr.clone()),
        review,
    }
}

/// The selection of line `index` of `items`.
fn select(items: &[Item], index: usize) -> Selection {
    Selection {
        index,
        path: items[index].path().to_string(),
    }
}

/// The selection in `items` after `previous`. Without one, the first worktree row, else the first line.
fn reselect(previous: Option<Selection>, items: &[Item]) -> Option<Selection> {
    let last = items.len().checked_sub(1)?;

    let index = match previous {
        Some(previous) => items
            .iter()
            .position(|item| item.path() == previous.path)
            .unwrap_or(previous.index.min(last)),
        None => items
            .iter()
            .position(|item| matches!(item, Item::Worktree(_)))
            .unwrap_or(0),
    };

    Some(select(items, index))
}

/// The selection in `prs` after `previous`: the same PR, else the same index, else the first PR.
fn reselect_pr(previous: Option<(usize, u64)>, prs: &[&Pr]) -> Option<(usize, u64)> {
    let last = prs.len().checked_sub(1)?;

    let index = match previous {
        Some((index, number)) => prs
            .iter()
            .position(|pr| pr.number == number)
            .unwrap_or(index.min(last)),
        None => 0,
    };

    Some((index, prs[index].number))
}

/// The selection in `prs` after moving `selected` by `delta`, stopping at the ends.
fn move_pr(selected: Option<(usize, u64)>, prs: &[&Pr], delta: isize) -> Option<(usize, u64)> {
    let last = prs.len().checked_sub(1)?;
    let index = selected.map_or(0, |(index, _)| index.saturating_add_signed(delta).min(last));

    Some((index, prs[index].number))
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode::{Backspace, Char, Down, Enter, Esc, Up};
    use ratatui::layout::Rect;

    use std::collections::HashSet;

    use super::*;
    use crate::model::{Ci, Review, WorktreeStats};
    use crate::ui::PaneHit;

    const USER: &str = "me";

    const MAIN: &str = "/s/o/r/main";

    /// The main checkout of `o/q`.
    const OTHER: &str = "/s/o/q/main";

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn command(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::SUPER)
    }

    fn option(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::ALT)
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
            main: MAIN.to_string(),
            org: "o".to_string(),
            repo: "r".to_string(),
            branch: name.to_string(),
            pr,
            author,
            stats: None,
            marked: false,
            rex: false,
            agents: Vec::new(),
        }
    }

    /// A board for tests, without repo rows. Each name in `mine` gets a row without a PR. Each name in `others` then gets a row with a PR by alice.
    fn board(mine: &[&str], others: &[&str]) -> Board {
        let mine = mine.iter().map(|name| row(name, None));
        let others = others
            .iter()
            .zip(1..)
            .map(|(name, number)| row(name, Some(pr(number, "alice"))));

        Board {
            worktrees: mine.chain(others).collect(),
            repos: vec![],
        }
    }

    /// The repo row of `o/r` with the open PRs `prs`.
    fn repo_row(prs: Option<Vec<Pr>>) -> RepoRow {
        RepoRow {
            main: MAIN.to_string(),
            org: "o".to_string(),
            repo: "r".to_string(),
            github: "gh-o/r".to_string(),
            name: "r".to_string(),
            prs,
            worktrees: 0,
            branches: HashSet::new(),
            terminals: 0,
            version: None,
            new_prs: HashSet::new(),
        }
    }

    /// `board` with the repo row of `o/r` and the open PRs `prs`.
    fn with_repo(board: Board, prs: Option<Vec<Pr>>) -> Board {
        Board {
            repos: vec![repo_row(prs)],
            ..board
        }
    }

    fn app(board: Board) -> App {
        let mut app = App::new(USER.to_string(), Hidden::default());
        app.set_board(board);
        app
    }

    fn selected_worktree(app: &App, pane: Pane) -> Option<String> {
        let items = app.items(pane);

        app.selected(pane)
            .map(|index| items[index].path().to_string())
    }

    /// Presses each character of `text`.
    fn type_text(app: &mut App, text: &str) {
        for char in text.chars() {
            app.key(press(Char(char)));
        }
    }

    /// The paths of the lines of the Worktrees pane.
    fn paths(app: &App) -> Vec<String> {
        app.items(Pane::Worktrees)
            .iter()
            .map(|item| item.path().to_string())
            .collect()
    }

    /// The numbers of the PRs the PRs pane shows.
    fn shown(app: &App) -> Vec<u64> {
        app.shown_prs().iter().map(|pr| pr.number).collect()
    }

    /// The open PRs 7 by alice, 8 by bob and 12 by carol.
    fn open_prs() -> Vec<Pr> {
        vec![pr(7, "alice"), pr(8, "bob"), pr(12, "carol")]
    }

    /// An app focused on the PRs pane of `o/r`, with `open_prs()`.
    fn prs_app() -> App {
        let mut app = app(with_repo(board(&[], &[]), Some(open_prs())));
        app.key(press(Char('3')));
        app
    }

    /// A board with the repo rows of `o/r` with `open_prs()` and of `o/q` with `other`, and one worktree in each.
    fn two_repos(other: Option<Vec<Pr>>) -> Board {
        let q = Row {
            main: OTHER.to_string(),
            repo: "q".to_string(),
            ..row("b", None)
        };

        Board {
            worktrees: vec![row("a", None), q],
            repos: vec![
                repo_row(Some(open_prs())),
                RepoRow {
                    main: OTHER.to_string(),
                    repo: "q".to_string(),
                    github: "gh-o/q".to_string(),
                    name: "q".to_string(),
                    ..repo_row(other)
                },
            ],
        }
    }

    /// Asserts that the row keys and the arrows give no action.
    fn assert_no_row_action(app: &mut App) {
        for code in [
            Char('e'),
            Char('i'),
            Char('g'),
            Char('o'),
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
        assert_eq!(app.key(command(Char('o'))), None);
        assert_eq!(app.key(option(Char('o'))), None);
        assert_eq!(app.dialog(), None);
    }

    /// The unmarked row of `name` without a PR, with stats that say whether its work is `merged`.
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
    fn three_focuses_the_prs_pane() {
        let mut app = app(with_repo(board(&["a"], &["x"]), None));

        assert_eq!(app.focus(), Pane::Worktrees);

        assert_eq!(app.key(press(Char('3'))), None);
        assert_eq!(app.focus(), Pane::Prs);

        assert_eq!(app.key(press(Char('2'))), None);
        assert_eq!(app.focus(), Pane::Repos);

        assert_eq!(app.key(press(Char('3'))), None);
        assert_eq!(app.focus(), Pane::Prs);

        assert_eq!(app.key(press(Char('1'))), None);
        assert_eq!(app.focus(), Pane::Worktrees);
        assert_eq!(app.dialog(), None);
    }

    #[test]
    fn the_selection_starts_on_the_first_worktree_and_reaches_the_main_line() {
        let mut app = app(with_repo(board(&["a", "b"], &[]), None));

        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(worktree("a"))
        );

        app.key(press(Up));

        assert_eq!(app.selected(Pane::Worktrees), Some(0));
        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(MAIN.to_string())
        );
        assert!(matches!(app.selected_item(), Some(Item::Main(_))));
    }

    #[test]
    fn the_repos_pane_lists_the_main_lines() {
        let mut app = app(with_repo(board(&["a"], &[]), None));

        app.key(press(Char('2')));

        assert_eq!(app.selected(Pane::Repos), Some(0));
        assert_eq!(selected_worktree(&app, Pane::Repos), Some(MAIN.to_string()));
    }

    #[test]
    fn row_keys_do_nothing_on_a_main_line() {
        let mut app = app(with_repo(board(&["a"], &[]), None));
        app.key(press(Char('2')));

        for code in [
            Char('e'),
            Char('i'),
            Char('g'),
            Char('r'),
            Char('R'),
            Char('d'),
            Esc,
        ] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
            assert_eq!(app.dialog(), None, "{code:?}");
        }

        assert_eq!(app.key(command(Enter)), None);
        assert_eq!(app.key(command(Char('o'))), None);
        assert_eq!(app.key(option(Char('o'))), None);
        assert_eq!(app.focus(), Pane::Repos);
    }

    #[test]
    fn o_on_a_main_line_opens_the_repo_on_github() {
        let mut app = app(with_repo(board(&["a"], &[]), None));

        for pane in ['1', '2'] {
            app.key(press(Char(pane)));
            app.key(press(Up));

            assert_eq!(
                app.key(press(Char('o'))),
                Some(Action::Browse {
                    url: "https://github.com/gh-o/r".to_string(),
                })
            );
        }
    }

    #[test]
    fn enter_on_a_repo_line_lists_its_prs_and_focuses_the_prs_pane() {
        let mut app = app(with_repo(board(&["a"], &[]), Some(open_prs())));
        app.key(press(Char('2')));

        assert_eq!(
            app.key(press(Enter)),
            Some(Action::ListPrs {
                main: MAIN.to_string(),
            })
        );
        assert_eq!(app.focus(), Pane::Prs);
        assert_eq!(app.selected(Pane::Prs), Some(0));
        assert_eq!(shown(&app), vec![7, 8, 12]);
    }

    #[test]
    fn enter_on_a_main_line_in_pane_1_selects_the_repo_and_focuses_the_prs_pane() {
        let mut app = app(two_repos(Some(vec![pr(30, "dora")])));

        assert_eq!(selected_worktree(&app, Pane::Repos), Some(MAIN.to_string()));

        app.key(press(Down));

        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(OTHER.to_string())
        );
        assert_eq!(
            app.key(press(Enter)),
            Some(Action::ListPrs {
                main: OTHER.to_string(),
            })
        );
        assert_eq!(app.focus(), Pane::Prs);
        assert_eq!(
            selected_worktree(&app, Pane::Repos),
            Some(OTHER.to_string())
        );
        assert_eq!(shown(&app), vec![30]);
    }

    #[test]
    fn enter_in_pane_1_on_a_repo_with_an_error_still_focuses_the_prs_pane() {
        let mut app = app(two_repos(None));
        app.key(press(Down));
        app.set_poll_error(Some("o/q: gh pr list failed".to_string()));

        assert_eq!(
            app.key(press(Enter)),
            Some(Action::ListPrs {
                main: OTHER.to_string(),
            })
        );
        assert_eq!(app.focus(), Pane::Prs);
        assert_eq!(app.selected(Pane::Repos), Some(1));
        assert_eq!(
            app.selected_repo().map(|repo| repo.main.as_str()),
            Some(OTHER)
        );
        assert_eq!(app.selected(Pane::Prs), None);
        assert!(shown(&app).is_empty());
    }

    #[test]
    fn esc_on_a_repo_with_new_prs_marks_them_seen() {
        let mut board = with_repo(board(&["a"], &[]), Some(open_prs()));
        board.repos[0].new_prs = HashSet::from([8]);
        let mut app = app(board);
        app.key(press(Up));

        assert_eq!(app.key(press(Esc)), None);

        app.key(press(Char('2')));

        assert_eq!(
            app.key(press(Esc)),
            Some(Action::Seen {
                main: MAIN.to_string(),
            })
        );
        assert_eq!(app.focus(), Pane::Repos);
    }

    #[test]
    fn esc_on_a_repo_without_new_prs_does_nothing() {
        let mut app = app(with_repo(board(&["a"], &[]), Some(open_prs())));
        app.key(press(Char('2')));

        assert_eq!(app.key(press(Esc)), None);
        assert_eq!(app.focus(), Pane::Repos);
        assert_eq!(app.dialog(), None);
    }

    #[test]
    fn the_prs_pane_follows_the_repos_selection() {
        let mut app = app(two_repos(Some(vec![pr(30, "dora"), pr(31, "eve")])));
        app.key(press(Char('3')));
        app.key(press(Down));

        assert_eq!(shown(&app), vec![7, 8, 12]);
        assert_eq!(app.selected(Pane::Prs), Some(1));

        app.key(press(Char('2')));
        app.key(press(Down));

        assert_eq!(
            app.selected_repo().map(|repo| repo.main.as_str()),
            Some(OTHER)
        );
        assert_eq!(shown(&app), vec![30, 31]);
        assert_eq!(app.selected(Pane::Prs), Some(0));

        app.key(press(Up));

        assert_eq!(shown(&app), vec![7, 8, 12]);
        assert_eq!(app.selected(Pane::Prs), Some(0));
    }

    #[test]
    fn the_prs_pane_hides_checked_out_prs() {
        let mut board = with_repo(board(&[], &[]), Some(open_prs()));
        board.repos[0].branches = HashSet::from(["pr-8".to_string(), "other".to_string()]);
        let mut app = app(board);
        app.key(press(Char('3')));

        assert_eq!(shown(&app), vec![7, 12]);

        app.key(press(Down));

        assert_eq!(
            app.key(press(Char('c'))),
            Some(checkout(
                &repo_row(Some(open_prs())),
                &pr(12, "carol"),
                false
            ))
        );
    }

    #[test]
    fn c_in_an_empty_prs_pane_does_nothing() {
        let mut held = with_repo(board(&[], &[]), Some(open_prs()));
        held.repos[0].branches = ["pr-7", "pr-8", "pr-12"].map(String::from).into();
        let mut checked_out = app(held);
        checked_out.key(press(Char('3')));

        let mut filtered = prs_app();
        filtered.key(press(Char('/')));
        type_text(&mut filtered, "zzz");
        filtered.key(press(Enter));

        let mut unlisted = app(with_repo(board(&[], &[]), None));
        unlisted.key(press(Char('3')));

        for app in [&mut checked_out, &mut filtered, &mut unlisted] {
            assert!(shown(app).is_empty());
            assert_eq!(app.selected(Pane::Prs), None);

            for code in [Char('c'), Char('r'), Char('o'), Down, Enter] {
                assert_eq!(app.key(press(code)), None, "{code:?}");
            }

            assert_eq!(app.focus(), Pane::Prs);
            assert_eq!(app.dialog(), None);
        }
    }

    #[test]
    fn a_click_in_the_prs_pane_selects_a_pr() {
        let mut app = app(with_repo(board(&["a"], &[]), Some(open_prs())));
        let pane = PaneHit {
            area: Rect::new(40, 20, 60, 10),
            rows: Rect::new(42, 22, 56, 7),
            offset: 0,
        };
        app.set_hits(Hits {
            prs: pane,
            ..Hits::default()
        });

        let first = Instant::now();

        assert_eq!(app.click(50, 23, first), None);
        assert_eq!(app.focus(), Pane::Prs);
        assert_eq!(app.selected(Pane::Prs), Some(1));

        assert_eq!(app.click(50, 23, first + Duration::from_millis(100)), None);
        assert_eq!(app.selected(Pane::Prs), Some(1));

        assert_eq!(app.click(50, 28, first), None);
        assert_eq!(app.selected(Pane::Prs), Some(1));

        app.key(press(Char('/')));

        assert_eq!(app.click(50, 22, first), None);
        assert_eq!(app.selected(Pane::Prs), Some(1));
    }

    #[test]
    fn the_prs_pane_moves_and_checks_out_with_c_or_r() {
        let repo = repo_row(Some(vec![pr(7, "alice"), pr(8, "bob")]));
        let mut app = app(with_repo(board(&[], &[]), repo.prs.clone()));
        app.key(press(Char('3')));

        for code in [Down, Char('j'), Char('e'), Char('d'), Char('t'), Enter] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
        }

        assert_eq!(app.selected(Pane::Prs), Some(1));
        assert_eq!(app.focus(), Pane::Prs);
        assert_eq!(app.dialog(), None);

        assert_eq!(
            app.key(press(Char('c'))),
            Some(checkout(&repo, &pr(8, "bob"), false))
        );
        assert_eq!(app.focus(), Pane::Prs);

        app.key(press(Char('k')));

        assert_eq!(
            app.key(press(Char('r'))),
            Some(checkout(&repo, &pr(7, "alice"), true))
        );
    }

    #[test]
    fn o_in_the_prs_pane_opens_the_pr_on_github() {
        let mut app = prs_app();
        app.key(press(Down));

        assert_eq!(
            app.key(press(Char('o'))),
            Some(Action::Browse {
                url: "https://github.com/gh-o/r/pull/8".to_string(),
            })
        );
        assert_eq!(app.focus(), Pane::Prs);
    }

    #[test]
    fn the_prs_pane_keeps_its_pr_across_boards() {
        let mut app = app(with_repo(
            board(&[], &[]),
            Some(vec![pr(7, "alice"), pr(8, "bob")]),
        ));
        app.key(press(Char('3')));
        app.key(press(Down));

        app.set_board(with_repo(
            board(&[], &[]),
            Some(vec![pr(9, "carol"), pr(7, "alice"), pr(8, "bob")]),
        ));

        assert_eq!(app.selected(Pane::Prs), Some(2));

        app.set_board(board(&[], &[]));

        assert_eq!(app.selected(Pane::Prs), None);
        assert!(shown(&app).is_empty());
    }

    #[test]
    fn f_on_a_main_line_opens_a_floating_shell_in_the_main_checkout() {
        let mut app = app(with_repo(board(&[], &[]), None));
        app.key(press(Char('2')));

        assert_eq!(
            app.key(press(Char('f'))),
            Some(Action::Float {
                label: "r".to_string(),
                folder: MAIN.to_string(),
            })
        );
    }

    #[test]
    fn t_on_a_main_line_asks_for_a_name_and_enter_creates_the_worktree() {
        let mut app = app(with_repo(board(&[], &[]), None));
        app.key(press(Char('2')));

        assert_eq!(app.key(press(Char('t'))), None);

        let new = |name: &str| NewWorktree {
            main: MAIN.to_string(),
            org: "o".to_string(),
            repo: "r".to_string(),
            name: name.to_string(),
        };

        assert_eq!(app.dialog(), Some(&Dialog::NewWorktree(new(""))));
        assert_eq!(app.key(press(Enter)), None);

        for code in [
            Char(' '),
            Char('f'),
            Char('i'),
            Char('x'),
            Char('q'),
            Backspace,
            Char(' '),
        ] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
        }

        assert_eq!(app.dialog(), Some(&Dialog::NewWorktree(new(" fix "))));
        assert_eq!(app.key(press(Enter)), Some(Action::NewWorktree(new("fix"))));
        assert_eq!(app.dialog(), None);

        app.key(press(Char('t')));
        app.key(press(Char('a')));

        assert_eq!(app.key(press(Esc)), None);
        assert_eq!(app.dialog(), None);
    }

    #[test]
    fn arrows_move_and_stop_at_the_ends() {
        let mut app = app(board(&["a", "b"], &["x"]));

        assert_eq!(app.selected(Pane::Worktrees), Some(0));
        app.key(press(Up));
        assert_eq!(app.selected(Pane::Worktrees), Some(0));

        app.key(press(Down));
        assert_eq!(app.selected(Pane::Worktrees), Some(1));

        app.key(press(Down));
        app.key(press(Down));
        assert_eq!(app.selected(Pane::Worktrees), Some(2));

        app.key(press(Up));
        assert_eq!(app.selected(Pane::Worktrees), Some(1));

        app.set_board(with_repo(board(&["a", "b"], &["x"]), None));
        app.key(press(Char('2')));
        app.key(press(Down));

        assert_eq!(app.selected(Pane::Repos), Some(0));
        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(worktree("b"))
        );
    }

    #[test]
    fn j_and_k_move_like_the_arrows() {
        let mut app = app(board(&["a", "b", "c"], &[]));

        app.key(press(Char('j')));
        app.key(press(Char('j')));
        app.key(press(Char('j')));
        assert_eq!(app.selected(Pane::Worktrees), Some(2));

        app.key(press(Char('k')));
        assert_eq!(app.selected(Pane::Worktrees), Some(1));

        app.key(press(Char('k')));
        app.key(press(Char('k')));
        assert_eq!(app.selected(Pane::Worktrees), Some(0));
    }

    #[test]
    fn the_selection_follows_its_worktree_across_boards() {
        let mut app = app(board(&["b", "c"], &["x", "y", "z"]));
        app.key(press(Down));
        app.key(press(Down));
        app.key(press(Down));

        app.set_board(board(&["a", "b", "c"], &["x", "y"]));

        assert_eq!(app.selected(Pane::Worktrees), Some(4));
        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(worktree("y"))
        );
    }

    #[test]
    fn a_vanished_row_gives_the_selection_to_the_row_in_its_place() {
        let mut app = app(board(&["a", "b", "c"], &[]));
        app.key(press(Down));

        app.set_board(board(&["a", "c"], &[]));
        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(worktree("c"))
        );

        app.set_board(board(&["a", "b", "c"], &[]));
        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(worktree("c"))
        );
    }

    #[test]
    fn a_vanished_last_row_moves_the_selection_to_the_new_last_row() {
        let mut app = app(board(&["a", "b", "c"], &[]));
        app.key(press(Down));
        app.key(press(Down));

        app.set_board(board(&["a", "b"], &[]));

        assert_eq!(app.selected(Pane::Worktrees), Some(1));
        assert_eq!(
            app.key(press(Char('e'))),
            Some(Action::Open {
                tool: "zed",
                worktree: worktree("b"),
            })
        );

        app.set_board(board(&["a"], &[]));

        assert_eq!(app.selected(Pane::Worktrees), Some(0));

        app.set_board(board(&[], &[]));

        assert_eq!(app.selected(Pane::Worktrees), None);
        assert_eq!(app.key(press(Char('e'))), None);
    }

    #[test]
    fn an_empty_pane_has_no_selection_and_row_keys_do_nothing() {
        let mut app = App::default();

        assert_eq!(app.board(), None);
        assert_eq!(app.selected(Pane::Worktrees), None);
        assert_no_row_action(&mut app);

        app.set_board(board(&["a"], &[]));
        app.key(press(Char('2')));

        assert_eq!(app.selected(Pane::Repos), None);
        assert_no_row_action(&mut app);
        assert_eq!(app.selected(Pane::Repos), None);

        app.set_board(with_repo(board(&["a"], &[]), None));

        assert_eq!(app.selected(Pane::Repos), Some(0));
    }

    #[test]
    fn row_keys_give_their_actions() {
        let mine = row("a", None);
        let review = row("b", Some(pr(7, "alice")));
        let board = Board {
            worktrees: vec![mine.clone(), review.clone()],
            repos: vec![],
        };
        let mut app = app(with_repo(board, None));

        assert_eq!(
            app.key(press(Char('e'))),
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
            app.key(press(Char('f'))),
            Some(Action::Float {
                label: "a".to_string(),
                folder: worktree("a"),
            })
        );
        assert_eq!(
            app.key(press(Char('o'))),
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
            app.key(option(Char('o'))),
            Some(Action::Page {
                worktree: worktree("a"),
            })
        );
        assert_eq!(app.key(command(Char('o'))), None);
        assert_eq!(app.notice(), Some("a has no open PR"));
        assert_eq!(app.key(press(Char('b'))), None);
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

        app.key(press(Down));

        assert_eq!(
            app.key(press(Char('e'))),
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
            app.key(command(Char('o'))),
            Some(Action::Browse {
                url: "https://github.com/gh-o/r/pull/7".to_string(),
            })
        );
        assert_eq!(app.notice(), None);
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
    fn h_hides_the_row_saves_and_selects_the_row_in_its_place() {
        let mut app = app(board(&["a", "b", "c"], &[]));
        app.key(press(Down));

        assert_eq!(
            app.key(press(Char('h'))),
            Some(Action::SaveHidden(Hidden::new([worktree("b")])))
        );
        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(worktree("c"))
        );

        let paths: Vec<String> = app
            .items(Pane::Worktrees)
            .iter()
            .map(|item| item.path().to_string())
            .collect();

        assert_eq!(paths, vec![worktree("a"), worktree("c")]);
    }

    #[test]
    fn hidden_rows_stay_hidden_across_boards() {
        let mut app = App::new(
            USER.to_string(),
            Hidden::new([worktree("a"), worktree("x")]),
        );
        app.set_board(board(&["a", "b"], &["x"]));

        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(worktree("b"))
        );
        assert_eq!(app.items(Pane::Worktrees).len(), 1);

        app.set_board(board(&["a"], &["x"]));

        assert!(app.items(Pane::Worktrees).is_empty());
        assert_eq!(app.selected(Pane::Worktrees), None);
    }

    #[test]
    fn shift_h_shows_the_hidden_rows_and_h_unhides_one() {
        let mut app = App::new(USER.to_string(), Hidden::new([worktree("a")]));
        app.set_board(board(&["a", "b"], &[]));

        assert_eq!(app.key(press(Char('H'))), None);
        assert!(app.hidden().shown());
        assert_eq!(app.items(Pane::Worktrees).len(), 2);

        app.key(press(Up));

        let mut unhidden = Hidden::default();
        unhidden.toggle_shown();

        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(worktree("a"))
        );
        assert_eq!(
            app.key(press(Char('h'))),
            Some(Action::SaveHidden(unhidden))
        );

        app.key(press(Char('H')));

        assert!(!app.hidden().shown());
        assert_eq!(app.items(Pane::Worktrees).len(), 2);
    }

    #[test]
    fn a_repo_with_only_hidden_rows_has_no_main_line() {
        let mut app = app(with_repo(board(&["a"], &[]), None));

        app.key(press(Char('h')));

        assert!(app.items(Pane::Worktrees).is_empty());
        assert_eq!(app.selected(Pane::Worktrees), None);
        assert_eq!(app.items(Pane::Repos).len(), 1);

        app.key(press(Char('H')));

        assert_eq!(app.items(Pane::Worktrees).len(), 2);
    }

    #[test]
    fn h_does_nothing_on_a_main_line() {
        let mut app = app(with_repo(board(&["a"], &[]), None));
        app.key(press(Char('2')));

        assert_eq!(app.key(press(Char('h'))), None);
        assert_eq!(app.hidden(), &Hidden::default());
    }

    #[test]
    fn d_on_my_unmerged_worktree_warns_and_forces() {
        let mut app = app(Board {
            worktrees: vec![with_merged("a", false), row("b", None)],
            repos: vec![],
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
            worktrees: vec![with_merged("a", true)],
            repos: vec![],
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
    fn delete_warns_only_on_my_unmerged_row() {
        let theirs = Row {
            pr: Some(pr(1, "alice")),
            author: "alice".to_string(),
            ..with_merged("x", false)
        };
        let mut app = app(Board {
            worktrees: vec![with_merged("a", false), theirs],
            repos: vec![],
        });

        app.key(press(Char('d')));

        assert_eq!(
            app.dialog(),
            Some(&Dialog::Delete {
                worktree: worktree("a"),
                branch: "a".to_string(),
                unmerged: true,
                force: true,
            })
        );

        app.key(press(Esc));
        app.key(press(Down));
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
    fn a_reset_outcome_opens_no_dialog_while_the_worktrees_filter_takes_keys() {
        let mut app = app(with_repo(board(&["a"], &[]), None));
        app.key(press(Char('/')));

        app.set_outcome(Outcome::ConfirmReset(reset()));

        assert_eq!(app.dialog(), None);
        assert_eq!(app.key(press(Char('y'))), None);
        assert_eq!(
            app.worktree_filter().map(|filter| filter.query.as_str()),
            Some("y")
        );
    }

    #[test]
    fn a_reset_outcome_opens_no_dialog_while_the_prs_filter_takes_keys() {
        let mut app = prs_app();
        app.key(press(Char('/')));

        app.set_outcome(Outcome::ConfirmReset(reset()));

        assert_eq!(app.dialog(), None);
        assert_eq!(app.key(press(Char('y'))), None);
        assert_eq!(
            app.prs_filter().map(|filter| filter.query.as_str()),
            Some("y")
        );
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
            worktrees: vec![marked, marked_without_pr, unmarked, review],
            repos: vec![],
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

        app.key(press(Down));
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
    fn question_mark_opens_the_help_and_esc_closes_it() {
        let marked = Row {
            marked: true,
            ..row("a", Some(pr(1, USER)))
        };
        let mut app = app(Board {
            worktrees: vec![marked, row("b", None)],
            repos: vec![],
        });

        assert_eq!(app.key(press(Char('?'))), None);
        assert_eq!(app.help(), Some(Help::default()));

        for code in [Char('e'), Enter, Char('q'), Char('d'), Char('2'), Char('?')] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
        }

        assert_eq!(app.dialog(), None);
        assert_eq!(app.focus(), Pane::Worktrees);
        assert_eq!(app.selected(Pane::Worktrees), Some(0));

        assert_eq!(app.key(press(Esc)), None);
        assert_eq!(app.help(), None);
    }

    #[test]
    fn the_help_scrolls_within_the_frame() {
        let mut app = app(board(&["a", "b"], &[]));
        app.set_height(13);
        app.key(press(Char('?')));

        app.key(press(Down));
        app.key(press(Char('j')));

        assert_eq!(app.help().map(Help::top), Some(2));
        assert_eq!(app.selected(Pane::Worktrees), Some(0));

        app.key(press(Up));

        assert_eq!(app.help().map(Help::top), Some(1));

        app.key(press(Char('k')));
        app.key(press(Char('k')));

        assert_eq!(app.help().map(Help::top), Some(0));
    }

    #[test]
    fn the_help_opens_over_the_prs_pane_and_esc_returns_to_it() {
        let mut app = prs_app();
        app.key(press(Down));

        assert_eq!(app.key(press(Char('?'))), None);
        assert!(app.help().is_some());
        assert_eq!(app.key(press(Char('c'))), None);

        app.key(press(Esc));

        assert_eq!(app.help(), None);
        assert_eq!(app.focus(), Pane::Prs);
        assert_eq!(app.selected(Pane::Prs), Some(1));
    }

    #[test]
    fn ctrl_c_quits_from_the_help() {
        let mut app = app(board(&["a"], &[]));
        app.key(press(Char('?')));

        assert_eq!(app.key(ctrl_c()), Some(Action::Quit));
    }

    #[test]
    fn n_or_esc_cancels_and_other_keys_are_ignored_in_the_dialog() {
        let marked = Row {
            marked: true,
            ..row("a", Some(pr(1, USER)))
        };
        let mut app = app(Board {
            worktrees: vec![marked, row("b", None)],
            repos: vec![],
        });
        app.key(press(Char('q')));

        for code in [Char('e'), Enter, Char('r'), Char('d'), Char('2'), Down] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
            assert_eq!(app.dialog(), Some(&Dialog::Quit));
        }

        assert_eq!(app.focus(), Pane::Worktrees);
        assert_eq!(app.selected(Pane::Worktrees), Some(0));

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
            for code in [Char('q'), Char('e'), Down] {
                let key = KeyEvent::new_with_kind(code, KeyModifiers::NONE, kind);
                assert_eq!(app.key(key), None, "{code:?} {kind:?}");
            }

            let ctrl_c = KeyEvent::new_with_kind(Char('c'), KeyModifiers::CONTROL, kind);
            assert_eq!(app.key(ctrl_c), None, "{kind:?}");
        }

        assert_eq!(app.dialog(), None);
        assert_eq!(app.selected(Pane::Worktrees), Some(0));
        assert_eq!(app.error(), Some("boom"));
    }

    #[test]
    fn slash_and_typed_text_narrow_the_worktrees_by_branch_number_title_and_author() {
        let footer = Row {
            stats: Some(WorktreeStats {
                title: Some("Fix footer".to_string()),
                ..WorktreeStats::default()
            }),
            ..row("c", None)
        };
        let mut board = board(&["feat-a", "feat-b"], &["x", "y"]);
        board.worktrees.push(footer);
        let mut app = app(with_repo(board, None));

        for (query, expected) in [
            ("FEAT-B", vec![MAIN.to_string(), worktree("feat-b")]),
            ("#2", vec![MAIN.to_string(), worktree("y")]),
            ("pr 1", vec![MAIN.to_string(), worktree("x")]),
            (
                "alice",
                vec![MAIN.to_string(), worktree("x"), worktree("y")],
            ),
            ("footer", vec![MAIN.to_string(), worktree("c")]),
            ("zzz", vec![]),
        ] {
            app.key(press(Char('/')));
            type_text(&mut app, query);

            assert_eq!(paths(&app), expected, "{query}");

            app.key(press(Esc));
        }

        assert_eq!(app.worktree_filter(), None);
        assert_eq!(paths(&app).len(), 6);
    }

    #[test]
    fn typing_mode_takes_action_keys_into_the_query() {
        let mut app = app(with_repo(board(&["a"], &[]), None));
        app.key(press(Char('/')));

        for code in [
            Char('q'),
            Char('h'),
            Char('j'),
            Char('k'),
            Char('d'),
            Char('1'),
            Char('2'),
            Char('?'),
            Char('/'),
            Char('H'),
        ] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
        }

        assert_eq!(
            app.worktree_filter().map(|filter| filter.query.as_str()),
            Some("qhjkd12?/H")
        );
        assert_eq!(app.dialog(), None);
        assert_eq!(app.help(), None);
        assert_eq!(app.focus(), Pane::Worktrees);
        assert!(!app.hidden().contains(&worktree("a")));
    }

    #[test]
    fn ctrl_c_quits_and_command_keys_add_nothing_while_typing() {
        let mut app = app(with_repo(board(&["a"], &[]), None));
        app.key(press(Char('/')));

        assert_eq!(app.key(command(Char('r'))), None);
        assert_eq!(
            app.worktree_filter().map(|filter| filter.query.as_str()),
            Some("")
        );
        assert_eq!(app.key(ctrl_c()), Some(Action::Quit));
    }

    #[test]
    fn enter_applies_the_filter_and_the_keys_act_on_the_narrowed_rows() {
        let mut app = app(with_repo(board(&["a", "b", "c"], &[]), None));
        app.key(press(Char('/')));
        type_text(&mut app, "b");

        assert_eq!(app.key(press(Enter)), None);
        assert_eq!(
            app.worktree_filter(),
            Some(&Filter {
                query: "b".to_string(),
                typing: false
            })
        );
        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(worktree("b"))
        );
        assert_eq!(
            app.key(press(Char('g'))),
            Some(Action::Lazygit {
                worktree: worktree("b")
            })
        );

        app.key(press(Down));
        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(worktree("b"))
        );

        app.key(press(Up));
        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(MAIN.to_string())
        );
    }

    #[test]
    fn esc_removes_the_filter_in_both_modes_and_then_dismisses_the_mark() {
        let marked = Row {
            marked: true,
            ..row("a", Some(pr(5, "alice")))
        };
        let mut app = app(with_repo(
            Board {
                worktrees: vec![marked, row("b", None)],
                repos: vec![],
            },
            None,
        ));

        app.key(press(Char('/')));
        type_text(&mut app, "a");
        assert_eq!(app.key(press(Esc)), None);
        assert_eq!(app.worktree_filter(), None);

        app.key(press(Char('/')));
        type_text(&mut app, "a");
        app.key(press(Enter));
        assert_eq!(app.key(press(Esc)), None);
        assert_eq!(app.worktree_filter(), None);

        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(worktree("a"))
        );
        assert_eq!(
            app.key(press(Esc)),
            Some(Action::Dismiss {
                worktree: worktree("a"),
                number: 5
            })
        );
    }

    #[test]
    fn slash_on_an_applied_filter_returns_to_typing_with_the_query() {
        let mut app = app(with_repo(board(&["a", "b"], &[]), None));
        app.key(press(Char('/')));
        type_text(&mut app, "b");
        app.key(press(Enter));

        app.key(press(Char('/')));
        type_text(&mut app, "x");

        assert_eq!(
            app.worktree_filter(),
            Some(&Filter {
                query: "bx".to_string(),
                typing: true
            })
        );
    }

    #[test]
    fn enter_on_a_blank_query_removes_the_filter() {
        let mut app = app(with_repo(board(&["a"], &[]), None));
        app.key(press(Char('/')));
        type_text(&mut app, " ");
        app.key(press(Enter));

        assert_eq!(app.worktree_filter(), None);
    }

    #[test]
    fn backspace_widens_and_arrows_move_while_typing() {
        let mut app = app(with_repo(board(&["a", "b", "c"], &[]), None));
        app.key(press(Char('/')));
        type_text(&mut app, "zz");
        assert!(paths(&app).is_empty());

        app.key(press(Backspace));
        app.key(press(Backspace));
        assert_eq!(paths(&app).len(), 4);

        app.key(press(Down));
        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(worktree("b"))
        );
        assert!(app.worktree_filter().is_some_and(|filter| filter.typing));
    }

    #[test]
    fn arrows_and_row_keys_on_an_empty_narrowed_list_do_nothing() {
        let mut app = app(with_repo(board(&["a"], &[]), None));
        app.key(press(Char('/')));
        type_text(&mut app, "zzz");

        app.key(press(Down));
        app.key(press(Up));
        assert_eq!(app.selected(Pane::Worktrees), None);

        app.key(press(Enter));

        for code in [
            Char('e'),
            Char('i'),
            Char('g'),
            Char('b'),
            Char('r'),
            Char('R'),
            Char('d'),
            Enter,
            Up,
            Down,
        ] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
        }

        assert_eq!(app.key(command(Enter)), None);
        assert_eq!(app.dialog(), None);
    }

    #[test]
    fn a_new_board_keeps_the_worktree_filter() {
        let mut app = app(with_repo(board(&["a", "b"], &[]), None));
        app.key(press(Char('/')));
        type_text(&mut app, "b");
        app.key(press(Enter));

        app.set_board(with_repo(board(&["a", "b", "bb"], &[]), None));

        assert_eq!(
            paths(&app),
            vec![MAIN.to_string(), worktree("b"), worktree("bb")]
        );
        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(worktree("b"))
        );
    }

    #[test]
    fn the_filter_stays_across_focus_changes_and_slash_does_nothing_in_the_repos_pane() {
        let mut app = app(with_repo(board(&["a", "b"], &[]), None));
        app.key(press(Char('/')));
        type_text(&mut app, "b");
        app.key(press(Enter));

        app.key(press(Char('2')));
        app.key(press(Char('/')));
        app.key(press(Esc));
        assert_eq!(
            app.worktree_filter(),
            Some(&Filter {
                query: "b".to_string(),
                typing: false
            })
        );

        app.key(press(Char('1')));
        assert_eq!(paths(&app), vec![MAIN.to_string(), worktree("b")]);
    }

    #[test]
    fn the_filter_applies_on_top_of_the_hidden_worktrees() {
        let mut app = app(with_repo(board(&["a", "b"], &[]), None));
        app.key(press(Char('/')));
        type_text(&mut app, "b");
        app.key(press(Enter));

        let action = app.key(press(Char('h')));
        assert_eq!(action, Some(Action::SaveHidden(app.hidden().clone())));
        assert!(paths(&app).is_empty());

        app.key(press(Char('H')));
        assert_eq!(paths(&app), vec![MAIN.to_string(), worktree("b")]);
    }

    #[test]
    fn slash_narrows_the_prs_pane_by_number_title_and_author() {
        let mut app = prs_app();

        for (query, expected) in [
            ("8", vec![8]),
            ("#1", vec![12]),
            ("pr 7", vec![7]),
            ("BOB", vec![8]),
            ("o", vec![8, 12]),
            ("zzz", vec![]),
        ] {
            app.key(press(Char('/')));
            type_text(&mut app, query);

            assert_eq!(shown(&app), expected, "{query}");
            assert_eq!(app.focus(), Pane::Prs, "{query}");

            app.key(press(Esc));
        }

        assert_eq!(shown(&app), vec![7, 8, 12]);
    }

    #[test]
    fn c_checks_out_the_selected_narrowed_pr() {
        let mut app = prs_app();
        app.key(press(Char('/')));
        type_text(&mut app, "carol");

        assert_eq!(
            app.prs_filter().map(|filter| filter.query.as_str()),
            Some("carol")
        );
        assert_eq!(app.selected(Pane::Prs), Some(0));

        app.key(press(Enter));

        assert_eq!(
            app.key(press(Char('c'))),
            Some(checkout(
                &repo_row(Some(open_prs())),
                &pr(12, "carol"),
                false
            ))
        );
    }

    #[test]
    fn typing_keeps_the_selected_pr_as_the_prs_narrow() {
        let mut app = prs_app();
        app.key(press(Down));
        app.key(press(Char('/')));
        type_text(&mut app, "o");

        assert_eq!(shown(&app), vec![8, 12]);
        assert_eq!(app.selected(Pane::Prs), Some(0));

        app.key(press(Enter));

        assert_eq!(
            app.key(press(Char('c'))),
            Some(checkout(&repo_row(Some(open_prs())), &pr(8, "bob"), false))
        );
    }

    #[test]
    fn typing_in_the_prs_filter_takes_action_keys_into_the_query() {
        let mut app = prs_app();
        app.key(press(Char('/')));

        for code in [
            Char('c'),
            Char('r'),
            Char('o'),
            Char('q'),
            Char('1'),
            Char('2'),
            Char('?'),
        ] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
        }

        assert_eq!(
            app.prs_filter().map(|filter| filter.query.as_str()),
            Some("croq12?")
        );
        assert_eq!(app.dialog(), None);
        assert_eq!(app.help(), None);
        assert_eq!(app.focus(), Pane::Prs);
    }

    #[test]
    fn esc_in_the_prs_pane_removes_the_filter() {
        let mut app = prs_app();
        app.key(press(Char('/')));
        type_text(&mut app, "bob");
        app.key(press(Esc));
        assert_eq!(app.prs_filter(), None);

        app.key(press(Char('/')));
        type_text(&mut app, "bob");
        app.key(press(Enter));
        assert_eq!(shown(&app), vec![8]);

        assert_eq!(app.key(press(Esc)), None);
        assert_eq!(app.prs_filter(), None);
        assert_eq!(shown(&app), vec![7, 8, 12]);

        assert_eq!(app.key(press(Esc)), None);
        assert_eq!(app.focus(), Pane::Prs);
    }

    #[test]
    fn a_new_board_keeps_the_prs_filter_and_its_pr() {
        let mut app = prs_app();
        app.key(press(Char('/')));
        type_text(&mut app, "o");
        app.key(press(Enter));
        app.key(press(Down));
        assert_eq!(app.selected(Pane::Prs), Some(1));

        app.set_board(with_repo(
            board(&[], &[]),
            Some(vec![pr(9, "dora"), pr(12, "carol"), pr(8, "bob")]),
        ));
        assert_eq!(shown(&app), vec![9, 12, 8]);
        assert_eq!(app.selected(Pane::Prs), Some(1));

        app.set_board(with_repo(board(&[], &[]), Some(vec![pr(8, "bob")])));
        assert_eq!(shown(&app), vec![8]);
        assert_eq!(app.selected(Pane::Prs), Some(0));
    }

    #[test]
    fn a_new_board_keeps_the_selected_pr_among_the_narrowed_prs() {
        let mut app = prs_app();
        app.key(press(Down));
        app.key(press(Char('/')));
        type_text(&mut app, "o");
        app.key(press(Enter));

        app.set_board(with_repo(board(&[], &[]), Some(open_prs())));

        assert_eq!(shown(&app), vec![8, 12]);
        assert_eq!(app.selected(Pane::Prs), Some(0));
        assert_eq!(
            app.key(press(Char('c'))),
            Some(checkout(&repo_row(Some(open_prs())), &pr(8, "bob"), false))
        );
    }

    #[test]
    fn the_prs_filter_leaves_the_worktree_filter_alone() {
        let mut app = app(with_repo(
            board(&["a"], &[]),
            Some(vec![pr(7, "alice"), pr(8, "bob")]),
        ));
        app.key(press(Char('/')));
        type_text(&mut app, "a");
        app.key(press(Enter));

        app.key(press(Char('2')));
        app.key(press(Enter));
        assert_eq!(app.prs_filter(), None);

        app.key(press(Char('/')));
        type_text(&mut app, "bob");

        assert_eq!(
            app.worktree_filter(),
            Some(&Filter {
                query: "a".to_string(),
                typing: false
            })
        );
        assert_eq!(shown(&app), vec![8]);
    }
}
