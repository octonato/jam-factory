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

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Position, Rect};

use crate::board::{Board, Item, RepoRow, Row};
use crate::branch::Reset;
use crate::client::Page;
use crate::filter::{Filter, Typed, issue_matches, pr_matches, row_matches};
use crate::help::Help;
use crate::hidden::Hidden;
use crate::model::{Issue, Pr};
use crate::rex;
use crate::ui::{self, Hits};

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
    /// Pane 3, with the PRs tab and the Issues tab.
    Prs,
}

/// A tab of pane 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    /// The open PRs of the selected repo.
    #[default]
    Prs,
    /// The open issues of the selected repo.
    Issues,
}

/// The tabs of pane 3, in the order of its title.
pub const TABS: [Tab; 2] = [Tab::Prs, Tab::Issues];

impl Tab {
    /// The tab `steps` places after this one in `TABS`, wrapping around.
    fn after(self, steps: usize) -> Tab {
        let index = TABS.iter().position(|tab| *tab == self).unwrap_or(0);

        TABS[(index + steps) % TABS.len()]
    }
}

/// The toggles that narrow the Worktrees pane.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Toggles {
    /// Keeps only the worktrees with an agentic session.
    active: bool,
    /// Keeps only the worktrees with a Rex session.
    terminal: bool,
}

impl Toggles {
    /// Whether the toggles keep `row`.
    fn keeps(self, row: &Row) -> bool {
        (!self.active || !row.agents.is_empty()) && (!self.terminal || row.rex)
    }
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
    /// Runs `claude` in a new tab of the Rex session of `row`, labelled with `author`.
    Claude { author: String, row: Box<Row> },
    /// Opens a dashboard page in the browser.
    Page(Page),
    /// Opens on GitHub the PR of the branch of `worktree`, open, closed or merged.
    BranchPr { worktree: String },
    /// Opens `url` in the browser.
    Browse { url: String },
    /// Dismisses the mark of the PR `number` in `worktree`.
    Dismiss { worktree: String, number: u64 },
    /// Deletes the agent state files of `worktree`.
    ClearAgents { worktree: String },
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
    /// Creates a worktree and opens its Rex session.
    NewWorktree(NewWorktree),
    /// Lists the PRs of every repo now.
    RefreshPrs,
    /// Lists the PRs of the main checkout `main` now.
    ListPrs { main: String },
    /// Lists the open issues of the main checkout `main` now.
    ListIssues { main: String },
    /// Saves the hidden worktrees and repos.
    SaveHidden(Hidden),
    /// Saves the hidden worktrees and repos, and lists the PRs of the unhidden repo of the main checkout `main` now.
    ShowRepo { hidden: Hidden, main: String },
    /// Quits the TUI.
    Quit,
}

/// The worktree `name` by `author` to create in the main checkout `main` of `org/repo`, for the issue `issue` if any.
#[derive(Debug, Clone, PartialEq)]
pub struct NewWorktree {
    pub main: String,
    pub org: String,
    pub repo: String,
    pub author: String,
    pub name: String,
    pub issue: Option<u64>,
    /// The parent of a child worktree.
    pub parent: Option<Parent>,
}

/// A worktree and the branch its child worktree starts from.
#[derive(Debug, Clone, PartialEq)]
pub struct Parent {
    pub worktree: String,
    pub branch: String,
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
    /// The open issues of the main checkout `main`.
    Issues { main: String, issues: Vec<Issue> },
    /// The error of a failed issue listing of the main checkout `main`.
    IssuesFailed { main: String, error: String },
    /// The end of the checkout of the PR `number` of the main checkout `main`, failed or not.
    CheckoutEnded { main: String, number: u64 },
}

/// A dialog that asks to confirm an action.
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    /// Asks to delete the worktree of `branch`. `unmerged` adds a warning, and `children` holds the branches of its child worktrees.
    Delete {
        worktree: String,
        branch: String,
        unmerged: bool,
        children: Vec<String>,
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
            Dialog::Delete { .. } | Dialog::Reset(_) => Some('y'),
            Dialog::NewWorktree(_) => None,
        }
    }

    /// The action the dialog confirms.
    fn action(self) -> Action {
        match self {
            Dialog::Delete {
                worktree, force, ..
            } => Action::Delete { worktree, force },
            Dialog::Reset(reset) => Action::ResetBranch(reset),
            Dialog::NewWorktree(new) => Action::NewWorktree(new),
        }
    }
}

/// The open issue modal: the issue it shows, scrolled to its body line `top`.
#[derive(Debug, Clone, PartialEq)]
pub struct IssueModal {
    issue: Issue,
    top: usize,
}

impl IssueModal {
    /// The issue the modal shows.
    pub fn issue(&self) -> &Issue {
        &self.issue
    }

    /// The first body line the modal shows.
    pub fn top(&self) -> usize {
        self.top
    }
}

/// The state of a tab of pane 3.
#[derive(Debug, Clone, PartialEq, Default)]
struct TabState {
    /// The main checkout of the repo the tab showed last.
    main: Option<String>,
    /// The index among the shown lines and the number of the selected PR or issue, or `None` without shown lines.
    selected: Option<(usize, u64)>,
    filter: Option<Filter>,
}

impl TabState {
    /// Whether the filter of the tab is in typing mode.
    fn typing(&self) -> bool {
        self.filter.as_ref().is_some_and(|filter| filter.typing)
    }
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
    /// The active tab of pane 3.
    tab: Tab,
    prs: TabState,
    issues_tab: TabState,
    /// The last listed open issues of each main checkout.
    issues: HashMap<String, Vec<Issue>>,
    /// The main checkouts whose issue listing runs.
    issue_requests: HashSet<String>,
    /// The error of the last failed issue listing of each main checkout.
    issue_errors: HashMap<String, String>,
    /// The main checkout the Issues tab showed at the last listing check.
    issues_shown: Option<String>,
    /// The main checkout and the number of each PR whose checkout runs.
    checkouts: HashSet<(String, u64)>,
    help: Option<Help>,
    issue_modal: Option<IssueModal>,
    /// The area of the last drawn frame.
    area: Rect,
    poll_error: Option<String>,
    action_error: Option<String>,
    notice: Option<String>,
    hidden: Hidden,
    worktree_filter: Option<Filter>,
    toggles: Toggles,
    /// Where the panes sat in the last drawn frame.
    hits: Hits,
    /// The pane, the line and the time of the last click on a line.
    last_click: Option<(Pane, usize, Instant)>,
}

impl App {
    /// The state of the TUI of the GitHub user `user`, with the `hidden` worktrees and repos and no board.
    pub fn new(user: String, hidden: Hidden) -> App {
        App {
            user,
            hidden,
            ..App::default()
        }
    }

    /// Shows `board`, keeping the selection of each pane on its line and the selection of each tab of pane 3 on its PR or issue.
    pub fn set_board(&mut self, board: Board) {
        self.board = Some(board);
        self.reselect_panes();
    }

    /// The board, or `None` before the first one.
    pub fn board(&self) -> Option<&Board> {
        self.board.as_ref()
    }

    /// The hidden worktrees and repos.
    pub fn hidden(&self) -> &Hidden {
        &self.hidden
    }

    /// Whether a reload of every repo lists the PRs of the main checkout `main`: it is not hidden, or it has a linked worktree.
    pub fn reloads(&self, main: &str) -> bool {
        let worktrees = self
            .board
            .as_ref()
            .and_then(|board| board.repo(main))
            .map_or(0, |repo| repo.worktrees);

        !self.hidden.contains_repo(main) || worktrees > 0
    }

    /// The filter of the Worktrees pane, if any.
    pub fn worktree_filter(&self) -> Option<&Filter> {
        self.worktree_filter.as_ref()
    }

    /// Whether the Worktrees pane shows only the worktrees with an agentic session.
    pub fn active_only(&self) -> bool {
        self.toggles.active
    }

    /// Whether the Worktrees pane shows only the worktrees with a Rex session.
    pub fn terminal_only(&self) -> bool {
        self.toggles.terminal
    }

    /// The filter of the PRs tab, if any.
    pub fn prs_filter(&self) -> Option<&Filter> {
        self.prs.filter.as_ref()
    }

    /// The filter of the Issues tab, if any.
    pub fn issues_filter(&self) -> Option<&Filter> {
        self.issues_tab.filter.as_ref()
    }

    /// The active tab of pane 3.
    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// The repo pane 3 shows: the selected repo of the Repos pane.
    pub fn selected_repo(&self) -> Option<&RepoRow> {
        let main = &self.repos.as_ref()?.path;

        self.board.as_ref()?.repo(main)
    }

    /// The last listed open issues of the main checkout `main`, or `None` before its first listing.
    pub fn issues(&self, main: &str) -> Option<&[Issue]> {
        self.issues.get(main).map(Vec::as_slice)
    }

    /// The error of the last failed issue listing of the main checkout `main`, if any.
    pub fn issues_error(&self, main: &str) -> Option<&str> {
        self.issue_errors.get(main).map(String::as_str)
    }

    /// The PRs the PRs tab shows: the open PRs of the selected repo that no worktree holds and its filter matches.
    pub fn shown_prs(&self) -> Vec<&Pr> {
        self.selected_repo()
            .map_or_else(Vec::new, |repo| shown_prs(repo, self.prs.filter.as_ref()))
    }

    /// The issues the Issues tab shows: the last listed open issues of the selected repo that its filter matches.
    pub fn shown_issues(&self) -> Vec<&Issue> {
        let Some(repo) = self.selected_repo() else {
            return Vec::new();
        };

        let filter = self.issues_tab.filter.as_ref();

        self.issues(&repo.main)
            .unwrap_or_default()
            .iter()
            .filter(|issue| filter.is_none_or(|filter| issue_matches(issue, &filter.query)))
            .collect()
    }

    /// The lines of `pane`, empty before the first board and for pane 3.
    pub fn items(&self, pane: Pane) -> Vec<Item<'_>> {
        self.board.as_ref().map_or_else(Vec::new, |board| {
            items(
                board,
                pane,
                &self.hidden,
                self.worktree_filter.as_ref(),
                self.toggles,
            )
        })
    }

    /// The pane with the focus.
    pub fn focus(&self) -> Pane {
        self.focus
    }

    /// The index of the selected row of `pane`, or `None` when the pane has no row.
    pub fn selected(&self, pane: Pane) -> Option<usize> {
        match pane {
            Pane::Prs => self.tab_state(self.tab).selected.map(|(index, _)| index),
            pane => self.selection(pane).map(|selection| selection.index),
        }
    }

    /// The selected line of the focused pane.
    pub fn selected_item(&self) -> Option<Item<'_>> {
        let selection = self.selection(self.focus)?;

        self.items(self.focus).get(selection.index).cloned()
    }

    /// The open dialog, if any.
    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    /// The open help page, if any.
    pub fn help(&self) -> Option<Help> {
        self.help
    }

    /// The open issue modal, if any.
    pub fn issue_modal(&self) -> Option<&IssueModal> {
        self.issue_modal.as_ref()
    }

    /// Sets the area of the last drawn frame.
    pub fn set_area(&mut self, area: Rect) {
        self.area = area;
    }

    /// Sets where the panes sat in the last drawn frame.
    pub fn set_hits(&mut self, hits: Hits) {
        self.hits = hits;
    }

    /// Applies a left click at `column` and `row` made at `now`. It focuses the pane under the click and selects the line.
    /// A second click on the same line of the Worktrees or Repos pane within `DOUBLE_CLICK` gives the action of `Enter`,
    /// and on the same issue it opens the issue modal.
    /// Clicks do nothing while the help page, the issue modal, a dialog or a filter in typing mode is open.
    pub fn click(&mut self, column: u16, row: u16, now: Instant) -> Option<Action> {
        if self.help.is_some()
            || self.issue_modal.is_some()
            || self.dialog.is_some()
            || self.typing()
        {
            return None;
        }

        self.poll_error = None;
        self.action_error = None;
        self.notice = None;

        self.click_line(Position::new(column, row), now)
            .or_else(|| self.first_issues_listing())
    }

    /// Focuses the pane under `position` and selects the line there. A double click on a line of the Worktrees or Repos pane gives the action of `Enter`.
    fn click_line(&mut self, position: Position, now: Instant) -> Option<Action> {
        let pane = [Pane::Worktrees, Pane::Repos, Pane::Prs]
            .into_iter()
            .find(|pane| self.hits.pane(*pane).area.contains(position))?;

        self.focus = pane;

        let hit = *self.hits.pane(pane);
        let index = hit
            .rows
            .contains(position)
            .then(|| hit.offset + usize::from(position.y - hit.rows.y));

        if pane == Pane::Prs {
            self.click_tab(index, now);

            return None;
        }

        let board = self.board.as_ref()?;
        let items = items(
            board,
            pane,
            &self.hidden,
            self.worktree_filter.as_ref(),
            self.toggles,
        );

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

        self.reselect_tabs();

        if !self.double_click(pane, index, now) {
            return None;
        }

        self.item_action(KeyCode::Enter, KeyModifiers::NONE)
    }

    /// Selects the line at `index` of the active tab of pane 3. Without a line there, the selection stays.
    /// A double click on an issue opens the issue modal.
    fn click_tab(&mut self, index: Option<usize>, now: Instant) {
        let numbers = self.shown_numbers(self.tab);
        let line = index.and_then(|index| Some((index, *numbers.get(index)?)));

        let Some((index, number)) = line else {
            self.last_click = None;

            return;
        };

        self.tab_state_mut(self.tab).selected = Some((index, number));

        if self.double_click(Pane::Prs, index, now) && self.tab == Tab::Issues {
            self.open_issue();
        }
    }

    /// Whether a click on the line `index` of `pane` at `now` makes a double click. It keeps the click to match the next one.
    fn double_click(&mut self, pane: Pane, index: usize, now: Instant) -> bool {
        let double = self.last_click.is_some_and(|(last_pane, last_index, at)| {
            last_pane == pane && last_index == index && now.duration_since(at) <= DOUBLE_CLICK
        });

        self.last_click = (!double).then_some((pane, index, now));

        double
    }

    /// Whether the checkout of the PR `number` of the main checkout `main` runs.
    pub fn checking_out(&self, main: &str, number: u64) -> bool {
        self.checkouts.contains(&(main.to_string(), number))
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
            Outcome::Issues { main, issues } => {
                self.issue_requests.remove(&main);
                self.issue_errors.remove(&main);
                self.issues.insert(main, issues);
                self.reselect_tab(Tab::Issues);
            }
            Outcome::IssuesFailed { main, error } => {
                self.issue_requests.remove(&main);
                self.issue_errors.insert(main, error.clone());
                self.action_error = Some(error);
            }
            Outcome::CheckoutEnded { main, number } => {
                self.checkouts.remove(&(main, number));
            }
        }
    }

    /// Whether the Worktrees pane filter or the filter of a tab of pane 3 is in typing mode.
    fn typing(&self) -> bool {
        let worktrees = self
            .worktree_filter
            .as_ref()
            .is_some_and(|filter| filter.typing);

        worktrees || TABS.iter().any(|tab| self.tab_state(*tab).typing())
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

        if let Some(modal) = self.issue_modal.take() {
            return self.issue_key(modal, key);
        }

        self.board_key(key).or_else(|| self.first_issues_listing())
    }

    /// Scrolls `help` with the arrows, `j` and `k`, closes it with `Esc`, and keeps it open on any other key.
    fn help_key(&mut self, mut help: Help, code: KeyCode) {
        let delta = match code {
            KeyCode::Esc => return,
            KeyCode::Up | KeyCode::Char('k') => -1,
            KeyCode::Down | KeyCode::Char('j') => 1,
            _ => 0,
        };

        help.scroll(delta, self.area.height);
        self.help = Some(help);
    }

    /// Scrolls `modal` with the arrows, `j` and `k`, stopping when its last body line shows. `Esc` closes it,
    /// `o` opens its issue on GitHub, and any other key keeps it open.
    fn issue_key(&mut self, mut modal: IssueModal, key: KeyEvent) -> Option<Action> {
        let delta = match key.code {
            KeyCode::Esc => return None,
            KeyCode::Up | KeyCode::Char('k') => -1,
            KeyCode::Down | KeyCode::Char('j') => 1,
            _ => 0,
        };

        let end = ui::issue_end(&modal.issue, self.area);
        modal.top = modal.top.saturating_add_signed(delta).min(end);

        let browse = key.code == KeyCode::Char('o') && key.modifiers.is_empty();
        let action = browse.then(|| Action::Browse {
            url: modal.issue.url.clone(),
        });

        self.issue_modal = Some(modal);

        action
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

        if let Some(tab) = TABS.into_iter().find(|tab| self.tab_state(*tab).typing()) {
            return self.tab_filter_key(tab, key);
        }

        let command = key.modifiers.contains(KeyModifiers::SUPER);
        let worktrees = self.focus == Pane::Worktrees;
        let prs = self.focus == Pane::Prs;
        let issues = prs && self.tab == Tab::Issues;

        match key.code {
            KeyCode::Char('r') if command => return self.reload(),
            KeyCode::Char('1') => self.focus = Pane::Worktrees,
            KeyCode::Char('2') => self.focus = Pane::Repos,
            KeyCode::Char('3') => self.focus = Pane::Prs,
            KeyCode::Char('[') if prs => self.tab = self.tab.after(TABS.len() - 1),
            KeyCode::Char(']') if prs => self.tab = self.tab.after(1),
            KeyCode::Char('H') => {
                self.hidden.toggle_shown();
                self.reselect_panes();
            }
            KeyCode::Char('a') if worktrees => {
                self.toggles.active = !self.toggles.active;
                self.reselect_panes();
            }
            KeyCode::Char('w') if worktrees => {
                self.toggles.terminal = !self.toggles.terminal;
                self.reselect_panes();
            }
            KeyCode::Char('/') if worktrees => {
                self.worktree_filter
                    .get_or_insert_with(Filter::typing)
                    .typing = true;
                self.reselect_panes();
            }
            KeyCode::Char('/') if prs => {
                self.tab_state_mut(self.tab)
                    .filter
                    .get_or_insert_with(Filter::typing)
                    .typing = true;
                self.reselect_tab(self.tab);
            }
            KeyCode::Esc if worktrees && self.worktree_filter.is_some() => {
                self.worktree_filter = None;
                self.reselect_panes();
            }
            KeyCode::Esc if prs && self.tab_state(self.tab).filter.is_some() => {
                self.tab_state_mut(self.tab).filter = None;
                self.reselect_tab(self.tab);
            }
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Char('q') => return Some(Action::Quit),
            KeyCode::Char('?') => self.help = Some(Help::default()),
            KeyCode::Enter if issues => self.open_issue(),
            code if prs => return self.tab_action(code, key.modifiers),
            code => return self.item_action(code, key.modifiers),
        }

        None
    }

    /// The action of `⌘r`: lists the issues of the shown repo on the Issues tab, and the PRs of every repo on the PRs tab.
    fn reload(&mut self) -> Option<Action> {
        match self.tab {
            Tab::Prs => Some(Action::RefreshPrs),
            Tab::Issues => {
                let main = self.selected_repo()?.main.clone();

                Some(self.list_issues(main))
            }
        }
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

    /// Applies `key` to the filter of `tab` in typing mode.
    fn tab_filter_key(&mut self, tab: Tab, key: KeyEvent) -> Option<Action> {
        let delta = type_filter(&mut self.tab_state_mut(tab).filter, key);

        self.reselect_tab(tab);
        self.move_selection(delta);

        None
    }

    /// The action of `code` with `modifiers` on the selected line of the active tab of pane 3.
    fn tab_action(&mut self, code: KeyCode, modifiers: KeyModifiers) -> Option<Action> {
        match self.tab {
            Tab::Prs => self.selected_pr_action(code, modifiers),
            Tab::Issues => self.selected_issue_action(code, modifiers),
        }
    }

    /// The action of `code` with `modifiers` on the selected PR of the PRs tab: `c` checks it out, `r` checks it out and reviews it,
    /// `o` opens it on GitHub, and `⌘o` opens its dashboard page. `c` and `r` do nothing while its checkout runs.
    fn selected_pr_action(&mut self, code: KeyCode, modifiers: KeyModifiers) -> Option<Action> {
        let repo = self.selected_repo()?;
        let index = self.selected(Pane::Prs)?;
        let prs = self.shown_prs();
        let pr = prs.get(index)?;

        match code {
            KeyCode::Char(key @ ('c' | 'r')) => {
                let action = checkout(repo, pr, key == 'r');
                let started = (repo.main.clone(), pr.number);

                self.checkouts.insert(started).then_some(action)
            }
            KeyCode::Char('o') if modifiers.contains(KeyModifiers::SUPER) => {
                Some(Action::Page(Page::Pr {
                    main: repo.main.clone(),
                    number: pr.number,
                }))
            }
            KeyCode::Char('o') if modifiers.is_empty() => Some(Action::Browse {
                url: repo.pr_url(pr.number),
            }),
            _ => None,
        }
    }

    /// The action of `code` with `modifiers` on the selected issue of the Issues tab: `o` opens it on GitHub,
    /// and `t` asks for the name of its worktree, with its slug filled in.
    fn selected_issue_action(&mut self, code: KeyCode, modifiers: KeyModifiers) -> Option<Action> {
        let repo = self.selected_repo()?;
        let issue = self.selected_issue()?;

        match code {
            KeyCode::Char('o') if modifiers.is_empty() => Some(Action::Browse {
                url: issue.url.clone(),
            }),
            KeyCode::Char('t') => {
                let new = NewWorktree {
                    main: repo.main.clone(),
                    org: repo.org.clone(),
                    repo: repo.repo.clone(),
                    author: self.user.clone(),
                    name: issue.slug.clone(),
                    issue: Some(issue.number),
                    parent: None,
                };

                self.dialog = Some(Dialog::NewWorktree(new));

                None
            }
            _ => None,
        }
    }

    /// The selected issue of the Issues tab.
    fn selected_issue(&self) -> Option<&Issue> {
        let (index, _) = self.issues_tab.selected?;

        self.shown_issues().get(index).copied()
    }

    /// Opens the issue modal on the selected issue of the Issues tab, if any.
    fn open_issue(&mut self) {
        self.issue_modal = self
            .selected_issue()
            .cloned()
            .map(|issue| IssueModal { issue, top: 0 });
    }

    /// The action that lists the issues of the repo the Issues tab shows, when that repo has no listing and none runs.
    /// After a failed listing, it lists again only when the tab shows the repo again.
    pub fn first_issues_listing(&mut self) -> Option<Action> {
        let shown = self
            .selected_repo()
            .filter(|_| self.tab == Tab::Issues)
            .map(|repo| repo.main.clone());

        let again = shown != self.issues_shown;
        self.issues_shown.clone_from(&shown);

        let main = shown?;

        if self.issues.contains_key(&main) || self.issue_requests.contains(&main) {
            return None;
        }

        if self.issue_errors.contains_key(&main) && !again {
            return None;
        }

        Some(self.list_issues(main))
    }

    /// Lists the issues of the main checkout `main` now.
    fn list_issues(&mut self, main: String) -> Action {
        self.issue_errors.remove(&main);
        self.issue_requests.insert(main.clone());
        self.issues_shown = Some(main.clone());

        Action::ListIssues { main }
    }

    /// The action of `code` with `modifiers` on the selected line of the focused pane.
    fn item_action(&mut self, code: KeyCode, modifiers: KeyModifiers) -> Option<Action> {
        match self.selected_item()? {
            Item::Main(repo) => {
                let repo = repo.clone();

                self.main_action(&repo, code, modifiers)
            }
            Item::Stack(_) => None,
            Item::Worktree(row, _) => {
                let row = row.clone();

                self.row_action(row, code, modifiers)
            }
        }
    }

    /// Applies `code` with `modifiers` on the main line of `repo`: `Enter` selects the repo in the Repos pane, lists the content of the active tab
    /// and focuses pane 3, `Esc` in the Repos pane dismisses its new PR mark, `t` asks for the name of a new worktree,
    /// `f` opens a Rex floating shell in the main checkout, `o` opens the repo on GitHub, `⌘o` opens its PRs page of the dashboard,
    /// and `h` in the Repos pane hides or unhides the repo.
    fn main_action(
        &mut self,
        repo: &RepoRow,
        code: KeyCode,
        modifiers: KeyModifiers,
    ) -> Option<Action> {
        match code {
            KeyCode::Char('o') if modifiers.contains(KeyModifiers::SUPER) => {
                return Some(Action::Page(Page::Prs {
                    main: repo.main.clone(),
                }));
            }
            KeyCode::Char('o') if modifiers.is_empty() => {
                return Some(Action::Browse {
                    url: repo.github_url(),
                });
            }
            KeyCode::Enter if modifiers.is_empty() => {
                self.select_repo(&repo.main);
                self.focus = Pane::Prs;

                let main = repo.main.clone();

                return Some(match self.tab {
                    Tab::Prs => Action::ListPrs { main },
                    Tab::Issues => self.list_issues(main),
                });
            }
            KeyCode::Esc if self.focus == Pane::Repos && !repo.new_prs.is_empty() => {
                return Some(Action::Seen {
                    main: repo.main.clone(),
                });
            }
            KeyCode::Char('h') if self.focus == Pane::Repos => {
                return Some(self.toggle_repo(&repo.main));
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
                    author: self.user.clone(),
                    name: String::new(),
                    issue: None,
                    parent: None,
                }));
            }
            _ => {}
        }

        None
    }

    /// Hides the repo of the main checkout `main`, or unhides it and drops its listed issues.
    fn toggle_repo(&mut self, main: &str) -> Action {
        self.hidden.toggle_repo(main);
        self.reselect_panes();

        let hidden = self.hidden.clone();

        if hidden.contains_repo(main) {
            return Action::SaveHidden(hidden);
        }

        self.issues.remove(main);
        self.issue_errors.remove(main);
        self.reselect_tab(Tab::Issues);

        Action::ShowRepo {
            hidden,
            main: main.to_string(),
        }
    }

    /// The action of the row key `code` with `modifiers` on `row`.
    fn row_action(&mut self, row: Row, code: KeyCode, modifiers: KeyModifiers) -> Option<Action> {
        let worktree = row.worktree.clone();
        let command = modifiers.contains(KeyModifiers::SUPER);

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
            KeyCode::Char('o') if command => Some(Action::Page(Page::Worktree { worktree })),
            KeyCode::Char('o') if modifiers.is_empty() => Some(Action::BranchPr { worktree }),
            KeyCode::Enter if !command => Some(Action::Rex {
                author: row.author.clone(),
                row: Box::new(row),
            }),
            KeyCode::Char('r') => Some(Action::Review {
                author: row.author.clone(),
                row: Box::new(row),
            }),
            KeyCode::Char('c') if !command => Some(Action::Claude {
                author: row.author.clone(),
                row: Box::new(row),
            }),
            KeyCode::Char('R') => Some(Action::CheckBranch {
                worktree,
                branch: row.branch,
            }),
            KeyCode::Char('t') => {
                self.dialog = Some(Dialog::NewWorktree(NewWorktree {
                    main: row.main,
                    org: row.org,
                    repo: row.repo,
                    author: self.user.clone(),
                    name: String::new(),
                    issue: None,
                    parent: Some(Parent {
                        worktree,
                        branch: row.branch,
                    }),
                }));
                None
            }
            KeyCode::Char('d') if command => Some(Action::ClearAgents { worktree }),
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

    /// The dialog that deletes `row`. It warns on my unmerged row, and forces the delete after the warning or on someone else's row.
    fn delete_dialog(&self, row: Row) -> Dialog {
        let own = row.author == self.user;
        let merged = row.stats.as_ref().is_some_and(|stats| stats.merged);
        let unmerged = own && !merged;

        let children = self.board.as_ref().map_or_else(Vec::new, |board| {
            board
                .children(&row)
                .into_iter()
                .map(|child| child.branch.clone())
                .collect()
        });

        Dialog::Delete {
            worktree: row.worktree,
            branch: row.branch,
            unmerged,
            children,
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
            &items(board, Pane::Worktrees, &self.hidden, filter, self.toggles),
        );
        self.repos = reselect(
            self.repos.take(),
            &items(board, Pane::Repos, &self.hidden, filter, self.toggles),
        );

        self.reselect_tabs();
    }

    /// Keeps the selection of each tab of pane 3 on its line, else on the line in its place.
    fn reselect_tabs(&mut self) {
        for tab in TABS {
            self.reselect_tab(tab);
        }
    }

    /// Keeps the selection of `tab` on its PR or issue, else on the line in its place. On another repo, it selects the first line.
    fn reselect_tab(&mut self, tab: Tab) {
        let main = self.repos.as_ref().map(|repos| repos.path.clone());
        let numbers = self.shown_numbers(tab);
        let state = self.tab_state_mut(tab);
        let previous = state.selected.filter(|_| main == state.main);

        state.selected = reselect_number(previous, &numbers);
        state.main = main;
    }

    /// Selects the line of the main checkout `main` in the Repos pane. For a hidden repo, it first shows the hidden worktrees and repos.
    fn select_repo(&mut self, main: &str) {
        if self.hidden.hides_repo(main) {
            self.hidden.toggle_shown();
            self.reselect_panes();
        }

        let Some(board) = &self.board else {
            return;
        };

        let items = items(board, Pane::Repos, &self.hidden, None, Toggles::default());

        if let Some(index) = items.iter().position(|item| item.path() == main) {
            self.repos = Some(select(&items, index));
        }

        self.reselect_tabs();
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
                let numbers = self.shown_numbers(self.tab);
                let state = self.tab_state_mut(self.tab);

                state.selected = move_number(state.selected, &numbers, delta);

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
            self.toggles,
        );
        let index = current
            .index
            .saturating_add_signed(delta)
            .min(items.len() - 1);
        let index = if delta < 0 && matches!(items[index], Item::Stack(_)) {
            index.saturating_sub(1)
        } else {
            index
        };

        *selection = Some(select(&items, index));

        self.reselect_tabs();
    }

    fn selection(&self, pane: Pane) -> Option<&Selection> {
        match pane {
            Pane::Worktrees => self.worktrees.as_ref(),
            Pane::Repos => self.repos.as_ref(),
            Pane::Prs => None,
        }
    }

    fn tab_state(&self, tab: Tab) -> &TabState {
        match tab {
            Tab::Prs => &self.prs,
            Tab::Issues => &self.issues_tab,
        }
    }

    fn tab_state_mut(&mut self, tab: Tab) -> &mut TabState {
        match tab {
            Tab::Prs => &mut self.prs,
            Tab::Issues => &mut self.issues_tab,
        }
    }

    /// The numbers of the PRs or the issues `tab` shows.
    fn shown_numbers(&self, tab: Tab) -> Vec<u64> {
        match tab {
            Tab::Prs => self.shown_prs().iter().map(|pr| pr.number).collect(),
            Tab::Issues => self
                .shown_issues()
                .iter()
                .map(|issue| issue.number)
                .collect(),
        }
    }
}

/// The lines of `pane` in `board`, without the worktrees and repos `hidden` leaves out
/// and the worktrees `filter` does not match or `toggles` leave out. Pane 3 has none.
fn items<'a>(
    board: &'a Board,
    pane: Pane,
    hidden: &Hidden,
    filter: Option<&Filter>,
    toggles: Toggles,
) -> Vec<Item<'a>> {
    let visible = |row: &Row| {
        !hidden.hides(&row.worktree)
            && filter.is_none_or(|filter| row_matches(row, &filter.query))
            && toggles.keeps(row)
    };

    match pane {
        Pane::Worktrees => board.items(&board.worktrees, visible),
        Pane::Repos => board
            .repos
            .iter()
            .filter(|repo| !hidden.hides_repo(&repo.main))
            .map(Item::Main)
            .collect(),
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

/// The selection of line `index` of `items`, or of the line after it for a stack line.
fn select(items: &[Item], index: usize) -> Selection {
    let index = if matches!(items[index], Item::Stack(_)) {
        index + 1
    } else {
        index
    };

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
            .position(|item| matches!(item, Item::Worktree(..)))
            .unwrap_or(0),
    };

    Some(select(items, index))
}

/// The selection among the lines numbered `numbers` after `previous`: the same number, else the same index, else the first line.
fn reselect_number(previous: Option<(usize, u64)>, numbers: &[u64]) -> Option<(usize, u64)> {
    let last = numbers.len().checked_sub(1)?;

    let index = match previous {
        Some((index, number)) => numbers
            .iter()
            .position(|shown| *shown == number)
            .unwrap_or(index.min(last)),
        None => 0,
    };

    Some((index, numbers[index]))
}

/// The selection among the lines numbered `numbers` after moving `selected` by `delta`, stopping at the ends.
fn move_number(
    selected: Option<(usize, u64)>,
    numbers: &[u64],
    delta: isize,
) -> Option<(usize, u64)> {
    let last = numbers.len().checked_sub(1)?;
    let index = selected.map_or(0, |(index, _)| index.saturating_add_signed(delta).min(last));

    Some((index, numbers[index]))
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode::{Backspace, Char, Down, Enter, Esc, Up};
    use ratatui::layout::Rect;

    use std::collections::HashSet;

    use super::*;
    use crate::agents::AgentState;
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

    /// The open issue `number` by `author`, assigned to `assignees`.
    fn issue(number: u64, author: &str, assignees: &[&str]) -> Issue {
        Issue {
            number,
            title: format!("Issue {number}"),
            author: author.to_string(),
            assignees: assignees.iter().map(ToString::to_string).collect(),
            body: String::new(),
            url: format!("https://github.com/o/r/issues/{number}"),
            slug: format!("issue-{number}"),
        }
    }

    /// The open issues 3 by alice, 4 by bob assigned to carol and dora, and 9 by erin.
    fn open_issues() -> Vec<Issue> {
        vec![
            issue(3, "alice", &[]),
            issue(4, "bob", &["carol", "dora"]),
            issue(9, "erin", &[]),
        ]
    }

    /// The outcome of a listing of `issues` in the main checkout `main`.
    fn listed(main: &str, issues: Vec<Issue>) -> Outcome {
        Outcome::Issues {
            main: main.to_string(),
            issues,
        }
    }

    /// The numbers of the issues the Issues tab shows.
    fn shown_issues(app: &App) -> Vec<u64> {
        app.shown_issues()
            .iter()
            .map(|issue| issue.number)
            .collect()
    }

    /// An app focused on the Issues tab of `o/r`, with `open_prs()` and `open_issues()`.
    fn issues_app() -> App {
        let mut app = prs_app();
        app.set_outcome(listed(MAIN, open_issues()));
        app.key(press(Char(']')));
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
            Char('c'),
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
                stack: None,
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
            Char('c'),
            Char('R'),
            Char('d'),
            Esc,
        ] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
            assert_eq!(app.dialog(), None, "{code:?}");
        }

        assert_eq!(app.key(command(Enter)), None);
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
    fn command_o_on_a_main_line_opens_its_prs_page() {
        let mut app = app(with_repo(board(&["a"], &[]), None));

        for pane in ['1', '2'] {
            app.key(press(Char(pane)));
            app.key(press(Up));

            assert_eq!(
                app.key(command(Char('o'))),
                Some(Action::Page(Page::Prs {
                    main: MAIN.to_string(),
                }))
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
    fn a_pr_checks_out_once_until_its_checkout_ends() {
        let mut app = prs_app();

        assert!(!app.checking_out(MAIN, 7));
        assert!(app.key(press(Char('c'))).is_some());
        assert!(app.checking_out(MAIN, 7));
        assert!(!app.checking_out(MAIN, 8));
        assert!(!app.checking_out(OTHER, 7));

        assert_eq!(app.key(press(Char('c'))), None);
        assert_eq!(app.key(press(Char('r'))), None);

        app.set_outcome(Outcome::CheckoutEnded {
            main: MAIN.to_string(),
            number: 7,
        });

        assert!(!app.checking_out(MAIN, 7));
        assert!(app.key(press(Char('r'))).is_some());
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
    fn command_o_in_the_prs_pane_opens_the_pr_page() {
        let mut app = prs_app();
        app.key(press(Down));

        assert_eq!(
            app.key(command(Char('o'))),
            Some(Action::Page(Page::Pr {
                main: MAIN.to_string(),
                number: 8,
            }))
        );
        assert_eq!(app.key(option(Char('o'))), None);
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
            author: USER.to_string(),
            name: name.to_string(),
            issue: None,
            parent: None,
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
            Some(Action::BranchPr {
                worktree: worktree("a"),
            })
        );
        assert_eq!(
            app.key(command(Char('o'))),
            Some(Action::Page(Page::Worktree {
                worktree: worktree("a"),
            }))
        );
        assert_eq!(app.notice(), None);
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
                row: Box::new(mine.clone()),
            })
        );
        assert_eq!(
            app.key(press(Char('c'))),
            Some(Action::Claude {
                author: USER.to_string(),
                row: Box::new(mine),
            })
        );
        assert_eq!(app.key(command(Char('c'))), None);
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
            app.key(press(Char('o'))),
            Some(Action::BranchPr {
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
                row: Box::new(review.clone()),
            })
        );
        assert_eq!(
            app.key(press(Char('c'))),
            Some(Action::Claude {
                author: "alice".to_string(),
                row: Box::new(review),
            })
        );
    }

    #[test]
    fn o_opens_the_pr_of_a_fork_checkout_from_its_worktree() {
        let fork = Pr {
            branch: "bob/patch-1".to_string(),
            ..pr(12, "bob")
        };
        let checkout = Row {
            branch: "bob/patch-1".to_string(),
            ..row("patch-1", Some(fork))
        };
        let board = Board {
            worktrees: vec![checkout],
            repos: vec![],
        };
        let mut app = app(with_repo(board, None));

        assert_eq!(
            app.key(press(Char('o'))),
            Some(Action::BranchPr {
                worktree: worktree("patch-1"),
            })
        );
        assert_eq!(app.notice(), None);
    }

    #[test]
    fn option_o_and_command_enter_do_nothing_on_a_row() {
        let mut app = app(with_repo(board(&["a"], &["b"]), None));

        for _ in 0..2 {
            assert_eq!(app.key(option(Char('o'))), None);
            assert_eq!(app.key(command(Enter)), None);
            assert_eq!(app.dialog(), None);
            assert_eq!(app.notice(), None);

            app.key(press(Down));
        }
    }

    #[test]
    fn command_r_refreshes_the_prs() {
        let mut app = app(board(&[], &[]));

        assert_eq!(app.key(command(Char('r'))), Some(Action::RefreshPrs));
        assert_eq!(app.key(press(Char('r'))), None);
    }

    #[test]
    fn command_r_lists_the_issues_of_the_shown_repo_on_the_issues_tab() {
        let mut app = app(two_repos(None));
        app.set_outcome(listed(MAIN, open_issues()));
        app.key(press(Char('3')));

        assert_eq!(app.key(press(Char(']'))), None);
        assert_eq!(
            app.key(command(Char('r'))),
            Some(Action::ListIssues {
                main: MAIN.to_string(),
            })
        );

        app.key(press(Char('2')));
        app.key(press(Down));
        app.set_outcome(listed(OTHER, open_issues()));

        assert_eq!(
            app.key(command(Char('r'))),
            Some(Action::ListIssues {
                main: OTHER.to_string(),
            })
        );

        app.key(press(Char('3')));
        app.key(press(Char('[')));

        assert_eq!(app.key(command(Char('r'))), Some(Action::RefreshPrs));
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
    fn h_does_nothing_on_a_main_line_of_the_worktrees_pane() {
        let mut app = app(with_repo(board(&["a"], &[]), None));
        app.key(press(Up));

        assert_eq!(app.key(press(Char('h'))), None);
        assert_eq!(app.hidden(), &Hidden::default());
    }

    #[test]
    fn h_hides_the_repo_and_keeps_its_worktrees() {
        let mut app = app(two_repos(None));
        let worktrees = paths(&app);
        app.key(press(Char('2')));

        assert_eq!(
            app.key(press(Char('h'))),
            Some(Action::SaveHidden(
                Hidden::default().with_repos([MAIN.to_string()])
            ))
        );
        assert_eq!(app.items(Pane::Repos).len(), 1);
        assert_eq!(
            selected_worktree(&app, Pane::Repos),
            Some(OTHER.to_string())
        );
        assert_eq!(paths(&app), worktrees);

        app.key(press(Char('h')));

        assert!(app.items(Pane::Repos).is_empty());
        assert!(app.selected_repo().is_none());
    }

    #[test]
    fn h_on_a_hidden_repo_shows_it_and_lists_its_prs_and_issues_again() {
        let mut app = issues_app();
        app.key(press(Char('2')));
        app.key(press(Char('h')));
        app.key(press(Char('H')));

        assert_eq!(selected_worktree(&app, Pane::Repos), Some(MAIN.to_string()));

        let mut unhidden = Hidden::default();
        unhidden.toggle_shown();

        assert_eq!(
            app.key(press(Char('h'))),
            Some(Action::ShowRepo {
                hidden: unhidden,
                main: MAIN.to_string(),
            })
        );
        assert_eq!(app.issues(MAIN), None);
        assert_eq!(
            app.first_issues_listing(),
            Some(Action::ListIssues {
                main: MAIN.to_string(),
            })
        );
    }

    #[test]
    fn enter_on_the_main_line_of_a_hidden_repo_shows_and_selects_it() {
        let mut app = App::new(
            USER.to_string(),
            Hidden::default().with_repos([MAIN.to_string()]),
        );
        app.set_board(two_repos(None));
        app.key(press(Up));

        assert_eq!(
            app.key(press(Enter)),
            Some(Action::ListPrs {
                main: MAIN.to_string(),
            })
        );
        assert!(app.hidden().shown());
        assert_eq!(app.selected_repo().unwrap().main, MAIN);
    }

    #[test]
    fn a_reload_skips_only_the_hidden_repos_without_worktrees() {
        let mut board = two_repos(None);
        board.repos[1].worktrees = 1;

        let mut app = app(board);

        assert!(app.reloads(MAIN));

        app.key(press(Char('2')));
        app.key(press(Char('h')));
        app.key(press(Char('h')));

        assert!(!app.reloads(MAIN));
        assert!(app.reloads(OTHER));
    }

    #[test]
    fn t_on_a_worktree_asks_for_the_name_of_its_child() {
        let mut app = app(board(&["a"], &["x"]));

        for (branch, key) in [("a", 'b'), ("x", 'y')] {
            assert_eq!(app.key(press(Char('t'))), None);
            app.key(press(Char(key)));

            let new = NewWorktree {
                main: MAIN.to_string(),
                org: "o".to_string(),
                repo: "r".to_string(),
                author: USER.to_string(),
                name: key.to_string(),
                issue: None,
                parent: Some(Parent {
                    worktree: worktree(branch),
                    branch: branch.to_string(),
                }),
            };

            assert_eq!(app.dialog(), Some(&Dialog::NewWorktree(new.clone())));
            assert_eq!(app.key(press(Enter)), Some(Action::NewWorktree(new)));

            app.key(press(Down));
        }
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
                    children: Vec::new(),
                    force: true,
                }),
                "{name}"
            );

            app.key(press(Esc));
            app.key(press(Down));
        }
    }

    /// The row of `name` with the parent `parent`.
    fn child(name: &str, parent: &str) -> Row {
        Row {
            parent: Some(parent.to_string()),
            ..row(name, None)
        }
    }

    #[test]
    fn d_on_a_parent_names_its_child_worktrees() {
        let mut app = app(Board {
            worktrees: vec![row("a", None), child("b", "a"), child("c", "b")],
            repos: vec![],
        });

        app.key(press(Char('d')));

        assert!(matches!(
            app.dialog(),
            Some(Dialog::Delete { branch, children, .. }) if branch == "a" && children == &["b"]
        ));
    }

    #[test]
    fn the_selection_skips_the_stack_line() {
        let mut app = app(with_repo(
            Board {
                worktrees: vec![row("a", None), child("b", "a"), row("z", None)],
                repos: vec![],
            },
            None,
        ));

        assert!(matches!(app.items(Pane::Worktrees)[1], Item::Stack(_)));
        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(worktree("a"))
        );

        app.key(press(Up));
        assert!(matches!(app.selected_item(), Some(Item::Main(_))));

        for name in ["a", "b", "z"] {
            app.key(press(Down));
            assert_eq!(
                selected_worktree(&app, Pane::Worktrees),
                Some(worktree(name))
            );
        }
    }

    #[test]
    fn a_click_on_the_stack_line_selects_the_root() {
        let mut app = app(with_repo(
            Board {
                worktrees: vec![row("a", None), child("b", "a")],
                repos: vec![],
            },
            None,
        ));
        let area = Rect::new(0, 0, 40, 10);
        app.set_hits(Hits {
            worktrees: PaneHit {
                area,
                rows: area,
                offset: 0,
            },
            ..Hits::default()
        });

        app.key(press(Down));
        app.click(1, 1, Instant::now());

        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(worktree("a"))
        );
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
                children: Vec::new(),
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
                children: Vec::new(),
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
                children: Vec::new(),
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
        app.key(press(Char('d')));

        app.set_outcome(Outcome::ConfirmReset(reset()));

        assert!(matches!(app.dialog(), Some(Dialog::Delete { .. })));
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
    fn an_issues_outcome_keeps_the_issues_of_its_main_checkout() {
        let issue = |number| Issue {
            number,
            title: format!("Issue {number}"),
            author: "alice".to_string(),
            assignees: Vec::new(),
            body: String::new(),
            url: format!("https://github.com/o/r/issues/{number}"),
            slug: format!("issue-{number}"),
        };
        let mut app = app(board(&["a"], &[]));

        assert_eq!(app.issues(MAIN), None);

        app.set_outcome(Outcome::Issues {
            main: MAIN.to_string(),
            issues: vec![issue(1), issue(2)],
        });
        app.set_outcome(Outcome::Issues {
            main: "/s/o/other/main".to_string(),
            issues: Vec::new(),
        });

        assert_eq!(app.issues(MAIN), Some(&[issue(1), issue(2)][..]));
        assert_eq!(app.issues("/s/o/other/main"), Some(&[][..]));

        app.set_outcome(Outcome::Issues {
            main: MAIN.to_string(),
            issues: vec![issue(3)],
        });

        assert_eq!(app.issues(MAIN), Some(&[issue(3)][..]));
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
        let unmarked = Row {
            to_submit: true,
            ..row("c", Some(pr(3, USER)))
        };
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
    fn q_quits_from_every_pane() {
        let mut app = app(board(&["a"], &[]));

        for pane in ['1', '2', '3'] {
            app.key(press(Char(pane)));

            assert_eq!(app.key(press(Char('q'))), Some(Action::Quit), "{pane}");
            assert_eq!(app.dialog(), None, "{pane}");
        }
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
        app.set_area(Rect::new(0, 0, 140, 13));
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
        app.key(press(Char('d')));

        for code in [
            Char('e'),
            Enter,
            Char('r'),
            Char('d'),
            Char('q'),
            Char('2'),
            Down,
        ] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
            assert!(
                matches!(app.dialog(), Some(Dialog::Delete { .. })),
                "{code:?}"
            );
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

        app.key(press(Char('d')));

        assert!(app.dialog().is_some());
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

        app.key(press(Char('d')));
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

    /// A board with the repo row of `o/r` and the rows `a`, `b` and `c`, where only `b` holds an agentic session.
    fn active_board() -> Board {
        let mut board = with_repo(board(&["a", "b", "c"], &[]), None);
        board.worktrees[1].agents = vec![AgentState::Idle];

        board
    }

    #[test]
    fn a_toggles_the_worktrees_without_a_claude_session() {
        let mut app = app(active_board());
        let all = vec![
            MAIN.to_string(),
            worktree("a"),
            worktree("b"),
            worktree("c"),
        ];

        assert_eq!(app.key(press(Char('a'))), None);
        assert!(app.active_only());
        assert_eq!(paths(&app), vec![MAIN.to_string(), worktree("b")]);
        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(worktree("b"))
        );

        app.key(press(Char('a')));
        assert!(!app.active_only());
        assert_eq!(paths(&app), all);
    }

    #[test]
    fn a_does_nothing_outside_the_worktrees_pane_and_types_into_the_filter() {
        let mut app = app(active_board());

        app.key(press(Char('2')));
        app.key(press(Char('a')));
        assert!(!app.active_only());

        app.key(press(Char('1')));
        app.key(press(Char('/')));
        app.key(press(Char('a')));
        assert!(!app.active_only());
        assert_eq!(
            app.worktree_filter().map(|filter| filter.query.as_str()),
            Some("a")
        );
    }

    #[test]
    fn the_active_filter_applies_on_top_of_the_filter() {
        let mut app = app(active_board());
        app.key(press(Char('/')));
        type_text(&mut app, "c");
        app.key(press(Enter));

        app.key(press(Char('a')));
        assert!(paths(&app).is_empty());
        assert_eq!(app.selected(Pane::Worktrees), None);
    }

    /// A board with the repo row of `o/r` and the rows `a`, `b` and `c`, where `b` holds an agentic session
    /// and `a` and `b` hold a Rex session.
    fn terminal_board() -> Board {
        let mut board = active_board();
        board.worktrees[0].rex = true;
        board.worktrees[1].rex = true;

        board
    }

    #[test]
    fn w_toggles_the_worktrees_without_a_rex_session() {
        let mut app = app(terminal_board());

        assert_eq!(app.key(press(Char('w'))), None);
        assert!(app.terminal_only());
        assert_eq!(
            paths(&app),
            vec![MAIN.to_string(), worktree("a"), worktree("b")]
        );

        app.key(press(Char('w')));
        assert!(!app.terminal_only());
        assert_eq!(paths(&app).len(), 4);
    }

    #[test]
    fn the_terminal_and_active_filters_combine() {
        let mut app = app(terminal_board());

        app.key(press(Char('w')));
        app.key(press(Char('a')));

        assert_eq!(paths(&app), vec![MAIN.to_string(), worktree("b")]);
    }

    #[test]
    fn w_does_nothing_outside_the_worktrees_pane() {
        let mut app = app(terminal_board());

        app.key(press(Char('2')));
        app.key(press(Char('w')));

        assert!(!app.terminal_only());
    }

    #[test]
    fn command_d_clears_the_agent_state_files_of_the_row() {
        let mut app = app(active_board());
        let selected = selected_worktree(&app, Pane::Worktrees).unwrap();

        assert_eq!(
            app.key(command(Char('d'))),
            Some(Action::ClearAgents { worktree: selected })
        );
        assert_eq!(app.dialog(), None);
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

    #[test]
    fn brackets_switch_the_tab_and_wrap_only_with_pane_3_focused() {
        let mut app = app(with_repo(board(&["a"], &[]), Some(open_prs())));
        app.set_outcome(listed(MAIN, open_issues()));

        for pane in ['1', '2'] {
            app.key(press(Char(pane)));

            for code in [Char('['), Char(']')] {
                assert_eq!(app.key(press(code)), None, "{pane} {code:?}");
                assert_eq!(app.tab(), Tab::Prs, "{pane} {code:?}");
            }
        }

        app.key(press(Char('3')));

        for (code, tab) in [
            (Char(']'), Tab::Issues),
            (Char(']'), Tab::Prs),
            (Char('['), Tab::Issues),
            (Char('['), Tab::Prs),
        ] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
            assert_eq!(app.tab(), tab, "{code:?}");
        }

        assert_eq!(app.focus(), Pane::Prs);
        assert_eq!(app.dialog(), None);
    }

    #[test]
    fn the_tab_and_each_filter_survive_repo_changes() {
        let mut app = app(two_repos(Some(vec![pr(30, "dora"), pr(31, "bob")])));
        app.set_outcome(listed(MAIN, open_issues()));
        app.set_outcome(listed(OTHER, open_issues()));
        app.key(press(Char('3')));
        app.key(press(Char('/')));
        type_text(&mut app, "bob");
        app.key(press(Enter));
        app.key(press(Char(']')));
        app.key(press(Char('/')));
        type_text(&mut app, "carol");
        app.key(press(Enter));

        app.key(press(Char('2')));
        app.key(press(Down));

        assert_eq!(
            app.selected_repo().map(|repo| repo.main.as_str()),
            Some(OTHER)
        );
        assert_eq!(app.tab(), Tab::Issues);
        assert_eq!(
            app.prs_filter().map(|filter| filter.query.as_str()),
            Some("bob")
        );
        assert_eq!(
            app.issues_filter().map(|filter| filter.query.as_str()),
            Some("carol")
        );
        assert_eq!(shown_issues(&app), vec![4]);
        assert_eq!(shown(&app), vec![31]);
    }

    #[test]
    fn each_tab_keeps_its_own_selection() {
        let mut app = issues_app();
        app.key(press(Char('[')));
        app.key(press(Down));
        app.key(press(Char(']')));

        assert_eq!(app.selected(Pane::Prs), Some(0));

        app.key(press(Down));
        app.key(press(Char('j')));

        assert_eq!(app.selected(Pane::Prs), Some(2));

        app.key(press(Char('[')));

        assert_eq!(app.selected(Pane::Prs), Some(1));

        app.key(press(Char(']')));
        app.key(press(Up));
        app.key(press(Char('k')));
        app.key(press(Char('k')));

        assert_eq!(app.selected(Pane::Prs), Some(0));
    }

    #[test]
    fn enter_on_a_repo_or_main_line_lists_the_active_tab() {
        let mut app = app(two_repos(None));
        app.set_outcome(listed(MAIN, open_issues()));
        app.key(press(Char('2')));

        assert_eq!(
            app.key(press(Enter)),
            Some(Action::ListPrs {
                main: MAIN.to_string(),
            })
        );
        assert_eq!(app.focus(), Pane::Prs);

        app.key(press(Char(']')));
        app.key(press(Char('2')));

        assert_eq!(
            app.key(press(Enter)),
            Some(Action::ListIssues {
                main: MAIN.to_string(),
            })
        );
        assert_eq!(app.focus(), Pane::Prs);

        app.key(press(Char('1')));
        app.key(press(Down));

        assert_eq!(
            selected_worktree(&app, Pane::Worktrees),
            Some(OTHER.to_string())
        );
        assert_eq!(
            app.key(press(Enter)),
            Some(Action::ListIssues {
                main: OTHER.to_string(),
            })
        );
        assert_eq!(app.focus(), Pane::Prs);
        assert_eq!(app.tab(), Tab::Issues);
        assert_eq!(
            app.selected_repo().map(|repo| repo.main.as_str()),
            Some(OTHER)
        );
        assert_eq!(app.key(press(Down)), None);
    }

    #[test]
    fn the_first_show_of_a_repo_lists_its_issues_once() {
        let mut app = app(two_repos(None));
        app.key(press(Char('3')));

        assert_eq!(
            app.key(press(Char(']'))),
            Some(Action::ListIssues {
                main: MAIN.to_string(),
            })
        );

        for code in [Char('['), Char(']'), Down, Char('2')] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
        }

        assert_eq!(
            app.key(press(Down)),
            Some(Action::ListIssues {
                main: OTHER.to_string(),
            })
        );
        assert_eq!(app.key(press(Up)), None);
        assert_eq!(app.key(press(Down)), None);

        app.set_outcome(listed(OTHER, open_issues()));
        app.set_outcome(listed(MAIN, Vec::new()));
        app.key(press(Char('3')));

        for code in [Char('['), Char(']'), Char('2'), Up, Down] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
        }
    }

    #[test]
    fn the_prs_tab_lists_no_issues() {
        let mut app = app(two_repos(None));
        app.key(press(Char('2')));

        for code in [Down, Up, Char('3')] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
        }

        assert_eq!(app.issues(MAIN), None);
    }

    /// The outcome of a failed listing in the main checkout `main`.
    fn failed(main: &str) -> Outcome {
        Outcome::IssuesFailed {
            main: main.to_string(),
            error: "gh: not logged in".to_string(),
        }
    }

    #[test]
    fn a_failed_listing_keeps_its_error_after_the_next_key() {
        let mut app = app(two_repos(None));
        app.key(press(Char('3')));
        app.key(press(Char(']')));
        app.set_outcome(failed(MAIN));

        assert_eq!(app.error(), Some("gh: not logged in"));
        assert_eq!(app.issues_error(MAIN), Some("gh: not logged in"));

        assert_eq!(app.key(press(Down)), None);

        assert_eq!(app.error(), None);
        assert_eq!(app.issues_error(MAIN), Some("gh: not logged in"));
        assert_eq!(app.issues(MAIN), None);
    }

    #[test]
    fn a_key_that_does_not_show_the_tab_again_lists_no_failed_repo() {
        let mut app = app(two_repos(None));
        app.key(press(Char('3')));
        app.key(press(Char(']')));
        app.set_outcome(failed(MAIN));

        for code in [Down, Up, Char('j'), Char('/'), Esc, Char('2'), Char('3')] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
        }

        assert_eq!(app.first_issues_listing(), None);
    }

    #[test]
    fn showing_the_tab_again_lists_a_failed_repo_once() {
        let mut app = app(two_repos(None));
        app.key(press(Char('3')));
        app.key(press(Char(']')));
        app.set_outcome(failed(MAIN));

        assert_eq!(app.key(press(Char(']'))), None);
        assert_eq!(
            app.key(press(Char('['))),
            Some(Action::ListIssues {
                main: MAIN.to_string(),
            })
        );
        assert_eq!(app.issues_error(MAIN), None);

        for code in [Char(']'), Char('['), Down] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
        }

        app.set_outcome(failed(MAIN));
        app.key(press(Char('2')));

        assert_eq!(
            app.key(press(Down)),
            Some(Action::ListIssues {
                main: OTHER.to_string(),
            })
        );

        app.set_outcome(listed(OTHER, open_issues()));

        assert_eq!(
            app.key(press(Up)),
            Some(Action::ListIssues {
                main: MAIN.to_string(),
            })
        );
        assert_eq!(app.key(press(Up)), None);
    }

    #[test]
    fn enter_lists_a_failed_repo_once() {
        let mut app = app(two_repos(None));
        app.key(press(Char('3')));
        app.key(press(Char(']')));
        app.set_outcome(failed(MAIN));
        app.key(press(Char('2')));

        assert_eq!(
            app.key(press(Enter)),
            Some(Action::ListIssues {
                main: MAIN.to_string(),
            })
        );
        assert_eq!(app.issues_error(MAIN), None);

        for code in [Down, Up] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
        }

        app.set_outcome(failed(MAIN));

        assert_eq!(app.key(press(Down)), None);
        assert_eq!(app.issues_error(MAIN), Some("gh: not logged in"));
    }

    #[test]
    fn a_listing_clears_the_error_of_its_repo() {
        let mut app = app(two_repos(None));
        app.set_outcome(failed(MAIN));
        app.set_outcome(listed(MAIN, open_issues()));

        assert_eq!(app.issues_error(MAIN), None);
        assert_eq!(app.issues(MAIN), Some(&open_issues()[..]));
    }

    #[test]
    fn a_click_on_a_repo_on_the_issues_tab_lists_its_issues_once() {
        let mut app = app(two_repos(None));
        app.set_outcome(listed(MAIN, open_issues()));
        app.key(press(Char('3')));
        app.key(press(Char(']')));
        app.set_hits(Hits {
            repos: PaneHit {
                area: Rect::new(0, 20, 40, 10),
                rows: Rect::new(2, 22, 36, 7),
                offset: 0,
            },
            ..Hits::default()
        });

        let first = Instant::now();

        assert_eq!(
            app.click(5, 23, first),
            Some(Action::ListIssues {
                main: OTHER.to_string(),
            })
        );
        assert_eq!(app.focus(), Pane::Repos);
        assert_eq!(app.click(5, 23, first + Duration::from_secs(1)), None);
    }

    #[test]
    fn slash_narrows_the_issues_by_number_title_author_and_assignees() {
        let mut app = issues_app();

        for (query, expected) in [
            ("#9", vec![9]),
            ("issue 3", vec![3]),
            ("BOB", vec![4]),
            ("carol", vec![4]),
            ("dora", vec![4]),
            ("zzz", vec![]),
        ] {
            app.key(press(Char('/')));
            type_text(&mut app, query);

            assert_eq!(shown_issues(&app), expected, "{query}");
            assert_eq!(app.focus(), Pane::Prs, "{query}");

            app.key(press(Esc));
        }

        assert_eq!(app.issues_filter(), None);
        assert_eq!(shown_issues(&app), vec![3, 4, 9]);

        app.key(press(Char('/')));
        type_text(&mut app, "[o]");

        assert_eq!(app.tab(), Tab::Issues);
        assert_eq!(
            app.issues_filter().map(|filter| filter.query.as_str()),
            Some("[o]")
        );
        assert_eq!(app.prs_filter(), None);
    }

    #[test]
    fn esc_removes_the_applied_issues_filter() {
        let mut app = issues_app();
        app.key(press(Char('/')));
        type_text(&mut app, "erin");
        app.key(press(Enter));

        assert_eq!(shown_issues(&app), vec![9]);
        assert_eq!(app.selected(Pane::Prs), Some(0));

        assert_eq!(app.key(press(Esc)), None);
        assert_eq!(app.issues_filter(), None);
        assert_eq!(shown_issues(&app), vec![3, 4, 9]);
        assert_eq!(app.selected(Pane::Prs), Some(2));
    }

    #[test]
    fn command_o_on_an_issue_does_nothing() {
        let mut app = issues_app();

        assert_eq!(app.key(command(Char('o'))), None);

        app.key(press(Enter));

        assert_eq!(app.key(command(Char('o'))), None);
        assert_eq!(modal_issue(&app), Some(3));
    }

    #[test]
    fn o_on_an_issue_opens_it_on_github() {
        let mut app = issues_app();
        app.key(press(Down));

        assert_eq!(
            app.key(press(Char('o'))),
            Some(Action::Browse {
                url: "https://github.com/o/r/issues/4".to_string(),
            })
        );

        for code in [Char('c'), Char('r'), Char('e'), Char('d')] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
        }

        assert_eq!(app.dialog(), None);
        assert_eq!(app.focus(), Pane::Prs);
    }

    /// The name dialog of the worktree of issue 4, with `name` typed in.
    fn issue_worktree(name: &str) -> Dialog {
        Dialog::NewWorktree(NewWorktree {
            main: MAIN.to_string(),
            org: "o".to_string(),
            repo: "r".to_string(),
            author: USER.to_string(),
            name: name.to_string(),
            issue: Some(4),
            parent: None,
        })
    }

    #[test]
    fn t_on_an_issue_asks_for_the_worktree_name_with_the_slug_filled_in() {
        let mut app = issues_app();
        app.key(press(Down));

        assert_eq!(app.key(press(Char('t'))), None);
        assert_eq!(app.dialog(), Some(&issue_worktree("issue-4")));
    }

    #[test]
    fn enter_in_the_issue_worktree_dialog_creates_the_worktree_with_the_edited_name() {
        let mut app = issues_app();
        app.key(press(Down));
        app.key(press(Char('t')));

        for code in [Backspace, Char('x'), Char(' ')] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
        }

        assert_eq!(app.dialog(), Some(&issue_worktree("issue-x ")));

        let Dialog::NewWorktree(new) = issue_worktree("issue-x") else {
            unreachable!()
        };

        assert_eq!(app.key(press(Enter)), Some(Action::NewWorktree(new)));
        assert_eq!(app.dialog(), None);
    }

    #[test]
    fn esc_in_the_issue_worktree_dialog_creates_nothing() {
        let mut app = issues_app();
        app.key(press(Down));
        app.key(press(Char('t')));

        assert_eq!(app.key(press(Esc)), None);
        assert_eq!(app.dialog(), None);
        assert_eq!(app.focus(), Pane::Prs);
    }

    #[test]
    fn o_and_t_in_an_empty_issues_tab_do_nothing() {
        let mut unlisted = app(with_repo(board(&[], &[]), None));
        unlisted.key(press(Char('3')));
        unlisted.key(press(Char(']')));

        let mut empty = prs_app();
        empty.set_outcome(listed(MAIN, Vec::new()));
        empty.key(press(Char(']')));

        for app in [&mut unlisted, &mut empty] {
            assert!(shown_issues(app).is_empty());
            assert_eq!(app.selected(Pane::Prs), None);

            for code in [Char('o'), Char('t'), Down, Enter] {
                assert_eq!(app.key(press(code)), None, "{code:?}");
            }

            assert_eq!(app.dialog(), None);
            assert_eq!(app.issue_modal(), None);
        }
    }

    #[test]
    fn a_click_in_the_issues_tab_selects_an_issue() {
        let mut app = issues_app();
        app.key(press(Char('1')));
        app.set_hits(Hits {
            prs: PaneHit {
                area: Rect::new(40, 20, 60, 10),
                rows: Rect::new(42, 22, 56, 7),
                offset: 0,
            },
            ..Hits::default()
        });

        let first = Instant::now();

        assert_eq!(app.click(50, 24, first), None);
        assert_eq!(app.focus(), Pane::Prs);
        assert_eq!(app.selected(Pane::Prs), Some(2));

        assert_eq!(app.click(50, 28, first), None);
        assert_eq!(app.selected(Pane::Prs), Some(2));

        app.key(press(Char('[')));

        assert_eq!(app.selected(Pane::Prs), Some(0));
    }

    #[test]
    fn the_selection_stays_on_its_issue_across_listings() {
        let mut app = issues_app();
        app.key(press(Down));

        app.set_outcome(listed(
            MAIN,
            vec![
                issue(10, "fred", &[]),
                issue(3, "alice", &[]),
                issue(4, "bob", &[]),
            ],
        ));

        assert_eq!(app.selected(Pane::Prs), Some(2));

        app.set_outcome(listed(OTHER, Vec::new()));

        assert_eq!(app.selected(Pane::Prs), Some(2));

        app.set_outcome(listed(MAIN, vec![issue(3, "alice", &[])]));

        assert_eq!(app.selected(Pane::Prs), Some(0));

        app.set_outcome(listed(MAIN, Vec::new()));

        assert_eq!(app.selected(Pane::Prs), None);
    }

    #[test]
    fn a_board_that_moves_the_repo_selection_asks_for_the_first_listing_once() {
        let mut app = app(two_repos(None));
        app.set_outcome(listed(MAIN, open_issues()));
        app.key(press(Char('3')));

        assert_eq!(app.key(press(Char(']'))), None);
        assert_eq!(app.first_issues_listing(), None);

        let mut board = two_repos(None);
        board.repos.remove(0);
        app.set_board(board);

        assert_eq!(
            app.selected_repo().map(|repo| repo.main.as_str()),
            Some(OTHER)
        );
        assert_eq!(
            app.first_issues_listing(),
            Some(Action::ListIssues {
                main: OTHER.to_string(),
            })
        );
        assert_eq!(app.first_issues_listing(), None);
    }

    /// The number of the issue the issue modal of `app` shows, if it is open.
    fn modal_issue(app: &App) -> Option<u64> {
        app.issue_modal().map(|modal| modal.issue().number)
    }

    /// The hits of a frame with the Worktrees pane on rows 0 to 19 and pane 3 on rows 20 to 29, its lines from row 22.
    fn pane_hits() -> Hits {
        Hits {
            worktrees: PaneHit {
                area: Rect::new(0, 0, 140, 20),
                rows: Rect::new(2, 2, 136, 17),
                offset: 0,
            },
            prs: PaneHit {
                area: Rect::new(40, 20, 60, 10),
                rows: Rect::new(42, 22, 56, 7),
                offset: 0,
            },
            ..Hits::default()
        }
    }

    /// An app on a 140×13 frame with the issue modal open on issue 4 of `o/r`, whose body is `body`.
    fn modal_app(body: &str) -> App {
        let mut app = prs_app();
        let issue = Issue {
            body: body.to_string(),
            ..issue(4, "bob", &[])
        };
        app.set_outcome(listed(MAIN, vec![issue]));
        app.key(press(Char(']')));
        app.set_area(Rect::new(0, 0, 140, 13));
        app.key(press(Enter));
        app
    }

    #[test]
    fn enter_on_an_issue_opens_the_issue_modal() {
        let mut app = issues_app();
        app.key(press(Down));

        assert_eq!(app.issue_modal(), None);
        assert_eq!(app.key(press(Enter)), None);
        assert_eq!(modal_issue(&app), Some(4));
        assert_eq!(app.issue_modal().map(IssueModal::top), Some(0));
        assert_eq!(app.focus(), Pane::Prs);
    }

    #[test]
    fn a_double_click_on_an_issue_opens_the_issue_modal() {
        let mut app = issues_app();
        app.set_hits(pane_hits());

        let first = Instant::now();

        assert_eq!(app.click(50, 23, first), None);
        assert_eq!(app.click(50, 23, first + Duration::from_secs(1)), None);
        assert_eq!(app.click(50, 24, first + Duration::from_millis(1100)), None);
        assert_eq!(app.issue_modal(), None);
        assert_eq!(app.selected(Pane::Prs), Some(2));

        assert_eq!(app.click(50, 24, first + Duration::from_millis(1200)), None);
        assert_eq!(modal_issue(&app), Some(9));
    }

    #[test]
    fn a_double_click_on_a_pr_opens_no_modal() {
        let mut app = prs_app();
        app.set_hits(pane_hits());

        let first = Instant::now();

        app.click(50, 23, first);
        app.click(50, 23, first + Duration::from_millis(100));

        assert_eq!(app.selected(Pane::Prs), Some(1));
        assert_eq!(app.issue_modal(), None);
    }

    #[test]
    fn the_issue_modal_scrolls_and_stops_at_the_ends() {
        let body: Vec<String> = (1..=30).map(|line| format!("line {line}")).collect();
        let mut app = modal_app(&body.join("\n"));
        let top = |app: &App| app.issue_modal().map(IssueModal::top);

        app.key(press(Up));
        app.key(press(Char('k')));

        assert_eq!(top(&app), Some(0));

        app.key(press(Down));
        app.key(press(Char('j')));

        assert_eq!(top(&app), Some(2));

        for _ in 0..30 {
            app.key(press(Down));
        }

        assert_eq!(top(&app), Some(20));

        app.key(press(Up));
        app.key(press(Char('k')));

        assert_eq!(top(&app), Some(18));
        assert_eq!(app.selected(Pane::Prs), Some(0));
    }

    #[test]
    fn a_short_issue_body_does_not_scroll() {
        let mut app = modal_app("One line");

        app.key(press(Down));
        app.key(press(Char('j')));

        assert_eq!(app.issue_modal().map(IssueModal::top), Some(0));
    }

    #[test]
    fn esc_closes_the_issue_modal_and_other_keys_do_nothing() {
        let mut app = issues_app();
        app.key(press(Enter));

        let modal = app.issue_modal().cloned();

        for code in [
            Char('q'),
            Char('?'),
            Char('t'),
            Char('c'),
            Char('/'),
            Char('['),
            Char('1'),
            Enter,
            Backspace,
        ] {
            assert_eq!(app.key(press(code)), None, "{code:?}");
            assert_eq!(app.issue_modal(), modal.as_ref(), "{code:?}");
        }

        assert_eq!(app.key(command(Char('r'))), None);
        assert_eq!(app.dialog(), None);
        assert_eq!(app.help(), None);
        assert_eq!(app.issues_filter(), None);
        assert_eq!(app.tab(), Tab::Issues);
        assert_eq!(app.focus(), Pane::Prs);

        assert_eq!(app.key(press(Esc)), None);
        assert_eq!(app.issue_modal(), None);
        assert_eq!(app.focus(), Pane::Prs);
        assert_eq!(app.selected(Pane::Prs), Some(0));
    }

    #[test]
    fn o_in_the_issue_modal_opens_the_issue_and_ctrl_c_quits() {
        let mut app = issues_app();
        app.key(press(Char('j')));
        app.key(press(Enter));

        assert_eq!(
            app.key(press(Char('o'))),
            Some(Action::Browse {
                url: "https://github.com/o/r/issues/4".to_string(),
            })
        );
        assert_eq!(modal_issue(&app), Some(4));
        assert_eq!(app.key(ctrl_c()), Some(Action::Quit));
    }

    #[test]
    fn clicks_do_nothing_while_the_issue_modal_is_open() {
        let mut app = issues_app();
        app.set_hits(pane_hits());
        app.key(press(Enter));

        let first = Instant::now();

        assert_eq!(app.click(50, 24, first), None);
        assert_eq!(app.click(50, 24, first + Duration::from_millis(100)), None);
        assert_eq!(app.click(5, 3, first), None);

        assert_eq!(app.focus(), Pane::Prs);
        assert_eq!(app.selected(Pane::Prs), Some(0));
        assert_eq!(modal_issue(&app), Some(3));
    }
}
