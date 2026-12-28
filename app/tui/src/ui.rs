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

//! The drawing of the TUI: the Worktrees and Repos panes, pane 3 with its tabs, the footer, the issue modal, the dialogs and the help page.

use std::mem;
use std::time::Duration;

use jam_board_core::version::BUILD_VERSION;
use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Clear, Padding, Paragraph, Row as TableRow, Table, TableState,
};

use crate::agents::AgentState;
use crate::app::{App, Dialog, IssueModal, Pane, TABS, Tab};
use crate::board::{Item, RepoRow, Row, Status, pr_status};
use crate::filter::Filter;
use crate::help::{self, Help};
use crate::model::{Ci, Issue, Pr, StackState, StackStats};
use crate::stack::{Need, Place, Stack, without_author};

/// The keys the footer lists on a worktree row, with their labels.
const KEYS: [(&str, &str); 18] = [
    ("e", "zed"),
    ("i", "intellij"),
    ("g", "lazygit"),
    ("f", "float"),
    ("o", "github"),
    ("r", "review"),
    ("c", "claude"),
    ("R", "refresh"),
    ("d", "delete"),
    ("h", "hide"),
    ("H", "hidden"),
    ("a", "active"),
    ("w", "terminal"),
    ("esc", "dismiss"),
    ("⌘r", "reload"),
    ("/", "filter"),
    ("?", "help"),
    ("q", "quit"),
];

/// The keys the footer lists on a main line of the Worktrees pane, with their labels.
const MAIN_KEYS: [(&str, &str); 8] = [
    ("enter", "PRs"),
    ("t", "worktree"),
    ("f", "float"),
    ("o", "github"),
    ("H", "hidden"),
    ("⌘r", "reload"),
    ("?", "help"),
    ("q", "quit"),
];

/// The keys the footer lists in the Repos pane, with their labels.
const REPO_KEYS: [(&str, &str); 9] = [
    ("enter", "PRs"),
    ("t", "worktree"),
    ("f", "float"),
    ("o", "github"),
    ("h", "hide"),
    ("H", "hidden"),
    ("⌘r", "reload"),
    ("?", "help"),
    ("q", "quit"),
];

/// The keys the footer lists in the PRs tab, with their labels.
const PR_KEYS: [(&str, &str); 7] = [
    ("c", "checkout"),
    ("r", "review"),
    ("o", "github"),
    ("/", "filter"),
    ("⌘r", "reload"),
    ("?", "help"),
    ("q", "quit"),
];

/// The keys the footer lists in the Issues tab, with their labels.
const ISSUE_KEYS: [(&str, &str); 5] = [
    ("t", "worktree"),
    ("o", "github"),
    ("/", "filter"),
    ("?", "help"),
    ("q", "quit"),
];

/// The keys the footer lists while the help page is open, with their labels.
const HELP_KEYS: [(&str, &str); 2] = [("↑↓", "scroll"), ("esc", "close")];

/// The keys the footer lists while the issue modal is open, with their labels.
const ISSUE_MODAL_KEYS: [(&str, &str); 3] = [("↑↓", "scroll"), ("o", "github"), ("esc", "close")];

/// The keys the footer lists while a filter is in typing mode, with their labels.
const FILTER_KEYS: [(&str, &str); 2] = [("enter", "apply"), ("esc", "clear")];

/// The last line of the delete and reset dialogs.
const CONFIRM: &str = " Confirm (y), Cancel (n/Esc) ";

/// The color of the action mark and of a blocked agent mark.
const ORANGE: Color = Color::Rgb(255, 165, 0);

/// The background of the selected line in the focused pane.
const SELECTED: Color = Color::Indexed(236);

/// The length of one blink of a working agent mark: shown for its first half, blank for its second.
pub const BLINK_CYCLE: Duration = Duration::from_secs(3);

/// The frames of the checkout mark, in order.
const SPINNER: [&str; 4] = ["◐", "◓", "◑", "◒"];

/// How long the checkout mark shows each frame of `SPINNER`.
const SPINNER_FRAME: Duration = Duration::from_millis(250);

/// The most dots an agent mark shows.
const MAX_DOTS: usize = 4;

/// The agent states the legend of the Worktrees pane lists, with their labels.
const LEGEND: [(AgentState, &str); 4] = [
    (AgentState::Idle, "idle"),
    (AgentState::Working, "working (blinks)"),
    (AgentState::Done, "done"),
    (AgentState::Blocked, "blocked"),
];

/// The stack states the legend of the Worktrees pane lists, with their labels.
const STACK_LEGEND: [(StackState, &str); 5] = [
    (StackState::InStep, "in step"),
    (StackState::Rebase, "to rebase"),
    (StackState::Ahead, "to sync"),
    (StackState::Rewritten, "sync again"),
    (StackState::Waits, "waits for parent"),
];

/// The most child worktrees the delete dialog names.
const MAX_CHILDREN: usize = 3;

/// The header texts of the table columns of the Worktrees pane. The blank session header keeps the session column `MAX_DOTS` cells wide.
const HEADER: [&str; 9] = [
    "Worktree", "    ", "PR", "Title", "CI", "Author", "Status", "+", "−",
];

/// The index of the worktree column in the rows of the Worktrees pane.
const WORKTREE_COLUMN: usize = 0;

/// The index of the title column in the rows of the Worktrees pane.
const TITLE_COLUMN: usize = 3;

/// The index of the added lines column in the rows of the Worktrees pane. The deleted lines column follows it.
const ADDED_COLUMN: usize = 7;

/// The header texts of the table columns of the Repos pane. The two blanks after `PRs` keep the place of the new PR mark.
const REPO_HEADER: [&str; 5] = ["Name", "PRs  ", "Worktrees", "Terminals", "Version"];

/// The index of the PRs column of the Repos pane. It and the next two columns align on the right.
const COUNT_COLUMN: usize = 1;

/// The index of the version column of the Repos pane.
const VERSION_COLUMN: usize = 4;

/// The header texts of the table columns of the PRs tab.
const PR_HEADER: [&str; 7] = ["PR", "Title", "CI", "Author", "Status", "+", "−"];

/// The index of the title column of the PRs tab.
const PR_TITLE_COLUMN: usize = 1;

/// The index of the added lines column of the PRs tab. The deleted lines column follows it.
const PR_ADDED_COLUMN: usize = 5;

/// The header texts of the table columns of the Issues tab.
const ISSUE_HEADER: [&str; 4] = ["Issue", "Title", "Author", "Assignees"];

/// The index of the title column of the Issues tab.
const ISSUE_TITLE_COLUMN: usize = 1;

/// The widest the issue modal gets, borders included.
const ISSUE_WIDTH: u16 = 100;

/// The spaces that replace a tab character in the body of the issue modal.
const TAB_SPACES: &str = "    ";

/// The cells between two table columns.
const COLUMN_SPACING: u16 = 2;

/// The cells a pane takes around its lines: two borders and two cells of padding.
const PANE_FRAME: usize = 4;

/// Where a pane sits on the screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PaneHit {
    /// The whole pane, borders included.
    pub area: Rect,
    /// The area of its lines, below the header.
    pub rows: Rect,
    /// The index of the first line shown.
    pub offset: usize,
}

/// Where the panes sit on the screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Hits {
    pub worktrees: PaneHit,
    pub repos: PaneHit,
    pub prs: PaneHit,
}

impl Hits {
    /// The hit area of `pane`.
    pub fn pane(&self, pane: Pane) -> &PaneHit {
        match pane {
            Pane::Worktrees => &self.worktrees,
            Pane::Repos => &self.repos,
            Pane::Prs => &self.prs,
        }
    }
}

/// Draws `app` on `frame` and gives where the panes sit. `elapsed` is the time since the TUI started.
pub fn draw(frame: &mut Frame, app: &App, elapsed: Duration) -> Hits {
    let [worktrees, bottom, footer] = Layout::vertical([
        Constraint::Percentage(60),
        Constraint::Percentage(40),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    let [repos, prs] =
        Layout::horizontal([Constraint::Length(repos_width(app)), Constraint::Fill(1)])
            .areas(bottom);

    let hits = Hits {
        worktrees: draw_pane(frame, app, Pane::Worktrees, worktrees, elapsed),
        repos: draw_pane(frame, app, Pane::Repos, repos, elapsed),
        prs: draw_pane(frame, app, Pane::Prs, prs, elapsed),
    };

    draw_footer(frame, app, footer);

    if let Some(modal) = app.issue_modal() {
        draw_issue(frame, modal);
    }

    if let Some(dialog) = app.dialog() {
        draw_dialog(frame, dialog);
    }

    if let Some(help) = app.help() {
        draw_help(frame, help);
    }

    hits
}

/// Whether `elapsed` falls in the first half of a `BLINK_CYCLE`.
fn blink_on(elapsed: Duration) -> bool {
    let cycle = BLINK_CYCLE.as_millis();

    elapsed.as_millis() % cycle < cycle / 2
}

/// The checkout mark at `elapsed`: a cyan spinner.
fn checkout_mark(elapsed: Duration) -> Span<'static> {
    let frames = elapsed.as_millis() / SPINNER_FRAME.as_millis();
    let index = (frames % SPINNER.len() as u128) as usize;

    Span::styled(SPINNER[index], Style::new().fg(Color::Cyan))
}

/// The width of the Repos pane: its widest cells, the spaces between its columns, its padding and its borders.
fn repos_width(app: &App) -> u16 {
    let lines = repo_lines(app);
    let columns = lines.header.len();

    let cells: usize = (0..columns)
        .map(|column| widest(&lines.header, &lines.cells, column))
        .sum();
    let spacing = usize::from(COLUMN_SPACING) * columns.saturating_sub(1);

    length(cells + spacing + PANE_FRAME)
}

/// Draws `pane` in `area`: its lines, or its loading or empty text, and gives where the pane and its lines sit.
/// `elapsed` is the time since the TUI started.
fn draw_pane(frame: &mut Frame, app: &App, pane: Pane, area: Rect, elapsed: Duration) -> PaneHit {
    let whole = area;
    let none = PaneHit {
        area: whole,
        ..PaneHit::default()
    };
    let focused = app.focus() == pane;

    let block = frame_block(focused)
        .title(title(app, pane, focused))
        .padding(Padding::horizontal(1));

    let block = match pane {
        Pane::Worktrees => block.title_bottom(legend(app)),
        Pane::Repos | Pane::Prs => block,
    };

    if app.board().is_none() {
        draw_text(frame, block, "Loading…", area);

        return none;
    }

    let filter = match (pane, app.tab()) {
        (Pane::Worktrees, _) => app.worktree_filter(),
        (Pane::Repos, _) => None,
        (Pane::Prs, Tab::Prs) => app.prs_filter(),
        (Pane::Prs, Tab::Issues) => app.issues_filter(),
    };
    let (block, area) = draw_filter(frame, block, filter, area);

    let table = match (pane, app.tab()) {
        (Pane::Worktrees, _) => worktree_lines(app, blink_on(elapsed)),
        (Pane::Repos, _) => repo_lines(app),
        (Pane::Prs, Tab::Prs) => pr_lines(app, elapsed),
        (Pane::Prs, Tab::Issues) => issue_lines(app),
    };

    if table.cells.is_empty() {
        draw_text(frame, block, empty(app, pane, filter.is_some()), area);

        return none;
    }

    let (rows, offset) = draw_table(frame, block, table, app.selected(pane), focused, area);

    PaneHit {
        area: whole,
        rows,
        offset,
    }
}

/// The header and the cells of a table, with the column that fills the free width, if any.
struct Lines {
    header: Vec<Line<'static>>,
    cells: Vec<Vec<Line<'static>>>,
    fill: Option<usize>,
}

/// The table of the Worktrees pane. `blink` is whether a working agent mark shows.
fn worktree_lines(app: &App, blink: bool) -> Lines {
    Lines {
        header: header(&HEADER, |column| column >= ADDED_COLUMN),
        cells: app
            .items(Pane::Worktrees)
            .iter()
            .map(|item| item_cells(item, app.hidden().contains(item.path()), blink))
            .collect(),
        fill: Some(TITLE_COLUMN),
    }
}

/// The table of the Repos pane.
fn repo_lines(app: &App) -> Lines {
    Lines {
        header: header(&REPO_HEADER, |column| {
            (COUNT_COLUMN..VERSION_COLUMN).contains(&column)
        }),
        cells: app
            .items(Pane::Repos)
            .iter()
            .map(|item| repo_cells(item, app.hidden().contains_repo(item.path())))
            .collect(),
        fill: None,
    }
}

/// The table of the PRs tab: the PRs it shows, each with the checkout mark at `elapsed` while its checkout runs,
/// else with the action mark when it is new.
fn pr_lines(app: &App, elapsed: Duration) -> Lines {
    let mark = |pr: &Pr| {
        let repo = app.selected_repo()?;

        if app.checking_out(&repo.main, pr.number) {
            return Some(checkout_mark(elapsed));
        }

        repo.new_prs.contains(&pr.number).then(action_mark)
    };

    Lines {
        header: header(&PR_HEADER, |column| column >= PR_ADDED_COLUMN),
        cells: app
            .shown_prs()
            .into_iter()
            .map(|pr| pr_cells(pr, mark(pr)))
            .collect(),
        fill: Some(PR_TITLE_COLUMN),
    }
}

/// The table of the Issues tab: the issues it shows.
fn issue_lines(app: &App) -> Lines {
    Lines {
        header: header(&ISSUE_HEADER, |_| false),
        cells: app.shown_issues().into_iter().map(issue_cells).collect(),
        fill: Some(ISSUE_TITLE_COLUMN),
    }
}

/// Draws the table `lines` in `block`, with the row `selected` on a dark gray background when `focused`, else in bold.
/// Gives the area of the lines and the index of the first line shown.
fn draw_table(
    frame: &mut Frame,
    block: Block,
    lines: Lines,
    selected: Option<usize>,
    focused: bool,
    area: Rect,
) -> (Rect, usize) {
    let widths = widths(&lines.header, &lines.cells, lines.fill);
    let inner = block.inner(area);
    let rows = Rect {
        y: inner.y.saturating_add(1),
        height: inner.height.saturating_sub(1),
        ..inner
    };

    let highlight = if focused {
        Style::new().bg(SELECTED)
    } else {
        Style::new().add_modifier(Modifier::BOLD)
    };

    let table = Table::new(lines.cells.into_iter().map(TableRow::new), widths)
        .header(TableRow::new(lines.header).style(Style::new().add_modifier(Modifier::BOLD)))
        .block(block)
        .column_spacing(COLUMN_SPACING)
        .row_highlight_style(highlight);

    let mut state = TableState::default().with_selected(selected);

    frame.render_stateful_widget(table, area, &mut state);

    (rows, state.offset())
}

/// The header of `texts`, with the columns where `right` holds aligned on the right.
fn header(texts: &[&'static str], right: impl Fn(usize) -> bool) -> Vec<Line<'static>> {
    texts
        .iter()
        .enumerate()
        .map(|(column, text)| align(Line::raw(*text), right(column)))
        .collect()
}

/// Draws `block` in `area`, with the dimmed `text` inside.
fn draw_text(frame: &mut Frame, block: Block, text: &str, area: Rect) {
    let text = Span::styled(text, Style::new().fg(Color::DarkGray));

    frame.render_widget(Paragraph::new(text).block(block), area);
}

/// Draws `block` in `area` with the bar of `filter` on its last inner line, and gives an empty block and the inner area above the bar.
/// Without a filter, it gives `block` and `area` unchanged.
fn draw_filter<'a>(
    frame: &mut Frame,
    block: Block<'a>,
    filter: Option<&Filter>,
    area: Rect,
) -> (Block<'a>, Rect) {
    let Some(filter) = filter else {
        return (block, area);
    };

    let inner = block.inner(area);
    frame.render_widget(block, area);

    let [lines, bar] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(inner);

    let cursor = if filter.typing { "█" } else { "" };
    let text = Span::styled(
        format!(" /{}{cursor}", filter.query),
        Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
    );

    frame.render_widget(Paragraph::new(text), bar);

    (Block::new(), lines)
}

/// The title of `pane`, in the title style of `focused`.
fn title(app: &App, pane: Pane, focused: bool) -> Line<'static> {
    let style = title_style(focused);

    match pane {
        Pane::Worktrees => Line::styled(worktrees_title(app), style),
        Pane::Repos => Line::styled(" [2]-Repos ", style),
        Pane::Prs => tabs_title(app, style),
    }
}

/// The title of the Worktrees pane, with the name of each toggle that is on.
fn worktrees_title(app: &App) -> String {
    let mut title = " [1]-Worktrees".to_string();

    if app.active_only() {
        title.push_str(" · active");
    }

    if app.terminal_only() {
        title.push_str(" · terminal");
    }

    title.push(' ');

    title
}

/// The title of pane 3 in `style`: its tabs joined by ` - `, the active one in the focused title style, then the repo it shows.
fn tabs_title(app: &App, style: Style) -> Line<'static> {
    let mut spans = vec![Span::styled(" [3]-", style)];

    for (index, tab) in TABS.into_iter().enumerate() {
        if index > 0 {
            spans.push(Span::styled(" - ", style));
        }

        let active = tab == app.tab();
        spans.push(Span::styled(tab_label(tab), title_style(active)));
    }

    if let Some(repo) = app.selected_repo() {
        spans.push(Span::styled(format!(" · {}", repo.name), style));
    }

    spans.push(Span::styled(" ", style));

    Line::from(spans)
}

/// The label of `tab` in the title of pane 3.
fn tab_label(tab: Tab) -> &'static str {
    match tab {
        Tab::Prs => "PRs",
        Tab::Issues => "Issues",
    }
}

/// The text of `pane` without lines. `filtered` is whether a filter exists.
fn empty(app: &App, pane: Pane, filtered: bool) -> &str {
    let unlisted = app.selected_repo().is_some_and(|repo| match app.tab() {
        Tab::Prs => repo.prs.is_none(),
        Tab::Issues => app.issues(&repo.main).is_none(),
    });

    let failed = app
        .selected_repo()
        .filter(|_| app.tab() == Tab::Issues)
        .and_then(|repo| app.issues_error(&repo.main));

    match (pane, app.tab(), filtered) {
        (Pane::Worktrees, _, true) => "No matching worktrees",
        (Pane::Worktrees, _, false) => match (app.active_only(), app.terminal_only()) {
            (true, true) => "No worktrees with an agentic session and a Rex session",
            (true, false) => "No worktrees with an agentic session",
            (false, true) => "No worktrees with a Rex session",
            (false, false) => "No worktrees",
        },
        (Pane::Repos, _, _) => "No repos",
        (Pane::Prs, _, _) if unlisted => failed.unwrap_or("Loading…"),
        (Pane::Prs, Tab::Prs, true) => "No matching PRs",
        (Pane::Prs, Tab::Prs, false) => "No PRs",
        (Pane::Prs, Tab::Issues, true) => "No matching issues",
        (Pane::Prs, Tab::Issues, false) => "No issues",
    }
}

fn title_style(focused: bool) -> Style {
    if focused {
        Style::new().fg(Color::Green).add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(Color::Reset)
    }
}

fn border_style(focused: bool) -> Style {
    if focused {
        Style::new().fg(Color::Green).add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(Color::Reset)
    }
}

/// A bordered block with rounded corners, in the border style of `focused`.
fn frame_block(focused: bool) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(border_style(focused))
}

/// The cells of `item` in the Worktrees pane, all dark gray when `hidden`. `blink` is whether a working agent mark shows.
fn item_cells(item: &Item, hidden: bool, blink: bool) -> Vec<Line<'static>> {
    let cells = match item {
        Item::Main(repo) => main_cells(repo),
        Item::Stack(stack) => stack_cells(stack),
        Item::Worktree(row, place) => row_cells(row, place.as_ref(), blink),
    };

    if hidden { gray(cells) } else { cells }
}

/// `cells` with every span in dark gray.
fn gray(mut cells: Vec<Line<'static>>) -> Vec<Line<'static>> {
    for span in cells.iter_mut().flat_map(|line| line.spans.iter_mut()) {
        span.style = Style::new().fg(Color::DarkGray);
    }

    cells
}

/// The cells of the main line of `repo`: its `org/repo` in the worktree column, the rest blank.
fn main_cells(repo: &RepoRow) -> Vec<Line<'static>> {
    let mut cells = vec![Line::default(); HEADER.len()];

    cells[WORKTREE_COLUMN] = Line::styled(
        format!("{}/{}", repo.org, repo.repo),
        Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
    );

    cells
}

/// The cells of the stack line of `stack`: its name, its number of worktrees and its most urgent need in the worktree column, the rest blank.
fn stack_cells(stack: &Stack) -> Vec<Line<'static>> {
    let gray = Style::new().fg(Color::DarkGray);

    let mut line = Line::from(vec![
        Span::styled("   ╭ ", gray),
        Span::styled(
            stack.name.to_string(),
            Style::new()
                .fg(Color::LightBlue)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!("  {} worktrees", stack.rows.len()), gray),
    ]);

    if let Some(need) = stack.need() {
        line.push_span(Span::styled(" · ", gray));
        line.push_span(need_text(need));
    }

    let mut cells = vec![Line::default(); HEADER.len()];
    cells[WORKTREE_COLUMN] = line;

    cells
}

/// The text of `need`, in the color of its stack mark.
fn need_text(need: Need) -> Span<'static> {
    let (state, text) = match need {
        Need::SyncAgain => (StackState::Rewritten, "sync again".to_string()),
        Need::Rebase(count) => (StackState::Rebase, format!("{count} to rebase")),
        Need::Sync(count) => (StackState::Ahead, format!("{count} to sync")),
        Need::Wait(count) => (StackState::Waits, format!("{count} waiting")),
        Need::Nothing => (StackState::InStep, "all in step".to_string()),
    };

    Span::styled(text, stack_look(state).1)
}

/// The glyph and the style of the stack mark of `state`.
fn stack_look(state: StackState) -> (&'static str, Style) {
    let (glyph, color) = match state {
        StackState::InStep => ("✓", Color::Green),
        StackState::Rebase => ("↓", ORANGE),
        StackState::Ahead => ("↑", Color::Cyan),
        StackState::Rewritten => ("✗", Color::Red),
        StackState::Waits => ("…", Color::DarkGray),
    };

    (glyph, Style::new().fg(color))
}

/// The stack mark of `stack`: its glyph, then its number of commits, if any.
fn stack_mark(stack: StackStats) -> Span<'static> {
    let (glyph, style) = stack_look(stack.state);

    match stack.commits {
        0 => Span::styled(glyph, style),
        commits => Span::styled(format!("{glyph}{commits}"), style),
    }
}

/// The cells of a worktree row at `place` in its stack, in the order of `HEADER`. `blink` is whether a working agent mark shows.
fn row_cells(row: &Row, place: Option<&Place>, blink: bool) -> Vec<Line<'static>> {
    let (added, deleted) = diff(row.lines());

    [
        branch(row, place),
        agent_dots(&row.agents, blink),
        pr_cell(row),
        row_title(row).into(),
        ci(row.pr.as_ref().map(|pr| &pr.ci)).into(),
        author(&row.author).into(),
        status(row.status()).into(),
        added.into(),
        deleted.into(),
    ]
    .into_iter()
    .enumerate()
    .map(|(column, line)| align(line, column >= ADDED_COLUMN))
    .collect()
}

/// The cells of the line of `item` in the Repos pane, in the order of `REPO_HEADER`, all dark gray when `hidden`.
fn repo_cells(item: &Item, hidden: bool) -> Vec<Line<'static>> {
    let Item::Main(repo) = item else {
        return Vec::new();
    };

    let cells = vec![
        Line::styled(repo.name.clone(), Style::new().fg(Color::Cyan)),
        pr_count(repo).right_aligned(),
        Line::raw(repo.worktrees.to_string()).right_aligned(),
        Line::raw(repo.terminals.to_string()).right_aligned(),
        Line::styled(
            repo.version.clone().unwrap_or_default(),
            Style::new().fg(Color::Green),
        ),
    ];

    if hidden { gray(cells) } else { cells }
}

/// The PR count of `repo`, then one space and the action mark when it has new PRs, else two blanks.
fn pr_count(repo: &RepoRow) -> Line<'static> {
    let count = repo
        .prs
        .as_ref()
        .map_or_else(String::new, |prs| prs.len().to_string());

    let mark = if repo.new_prs.is_empty() {
        Span::raw(" ")
    } else {
        action_mark()
    };

    Line::from(vec![Span::raw(count), Span::raw(" "), mark])
}

/// The cells of `pr` in the PRs pane, in the order of `PR_HEADER`, with `mark` after its number.
fn pr_cells(pr: &Pr, mark: Option<Span<'static>>) -> Vec<Line<'static>> {
    let (added, deleted) = diff(Some((pr.additions, pr.deletions)));

    [
        marked_number(Some(pr), mark),
        Span::raw(pr.title.clone()).into(),
        ci(Some(&pr.ci)).into(),
        author(&pr.author).into(),
        status(Some(pr_status(pr))).into(),
        added.into(),
        deleted.into(),
    ]
    .into_iter()
    .enumerate()
    .map(|(column, line)| align(line, column >= PR_ADDED_COLUMN))
    .collect()
}

/// The cells of `issue` in the Issues tab, in the order of `ISSUE_HEADER`.
fn issue_cells(issue: &Issue) -> Vec<Line<'static>> {
    vec![
        yellow_number(issue.number).into(),
        Span::raw(issue.title.clone()).into(),
        author(&issue.author).into(),
        author(&issue.assignees.join(", ")).into(),
    ]
}

/// `line` aligned to the right when `right`, else unchanged.
fn align(line: Line<'static>, right: bool) -> Line<'static> {
    if right { line.right_aligned() } else { line }
}

/// The column widths of a table with `header` and `rows`: each fits its widest cell, and the `fill` column fills the rest.
fn widths(header: &[Line], rows: &[Vec<Line>], fill: Option<usize>) -> Vec<Constraint> {
    (0..header.len())
        .map(|column| {
            if Some(column) == fill {
                return Constraint::Fill(1);
            }

            Constraint::Length(length(widest(header, rows, column)))
        })
        .collect()
}

/// The width of the widest cell of `column` in `header` and `rows`.
fn widest(header: &[Line], rows: &[Vec<Line>], column: usize) -> usize {
    std::iter::once(header)
        .chain(rows.iter().map(Vec::as_slice))
        .filter_map(|cells| cells.get(column))
        .map(Line::width)
        .max()
        .unwrap_or(0)
}

/// The Rex mark of `row`: a green triangle, or a blank.
fn rex_mark(row: &Row) -> Span<'static> {
    if row.rex {
        Span::styled("▶", Style::new().fg(Color::Green))
    } else {
        Span::raw(" ")
    }
}

/// The agent mark of `agents`: the dots of the first `MAX_DOTS` states. A working dot is blank unless `blink`.
fn agent_dots(agents: &[AgentState], blink: bool) -> Line<'static> {
    agents
        .iter()
        .take(MAX_DOTS)
        .map(|&agent| agent_dot(agent, blink))
        .collect()
}

/// The dot of `agent`: a circle in the color of its state. A working dot is blank unless `blink`.
fn agent_dot(agent: AgentState, blink: bool) -> Span<'static> {
    match agent {
        AgentState::Blocked => Span::styled("●", Style::new().fg(ORANGE)),
        AgentState::Done => Span::styled("●", Style::new().fg(Color::Green)),
        AgentState::Working if !blink => Span::raw(" "),
        AgentState::Working | AgentState::Idle => Span::styled("○", Style::new().fg(Color::Green)),
    }
}

/// The legend of the Worktrees pane: each agent dot, the action mark and the submit mark, with its label.
/// It adds the stack marks when a row shows one.
fn legend(app: &App) -> Line<'static> {
    let mut spans = vec![Span::raw(" ")];

    for (agent, label) in LEGEND {
        spans.push(agent_dot(agent, true));
        spans.push(Span::raw(format!(" {label}  ")));
    }

    spans.push(action_mark());
    spans.push(Span::raw(" PR activity  "));
    spans.push(submit_mark());
    spans.push(Span::raw(" review to submit "));

    let stacked = app
        .items(Pane::Worktrees)
        .iter()
        .any(|item| matches!(item, Item::Worktree(row, _) if row.stack().is_some()));

    if stacked {
        for (state, label) in STACK_LEGEND {
            let (glyph, style) = stack_look(state);

            spans.push(Span::styled(format!(" {glyph}"), style));
            spans.push(Span::raw(format!(" {label} ")));
        }
    }

    Line::from(spans).style(Style::new().fg(Color::Reset))
}

/// The branch of `row`, or its short sha when HEAD is detached, after the Rex mark in a three-cell indent and before the stack mark.
/// With a `place`, it is the connectors and the name of that place.
fn branch(row: &Row, place: Option<&Place>) -> Line<'static> {
    let connectors = place.map_or("", |place| &place.connectors);
    let name = place.map_or(row.branch.as_str(), |place| place.name);

    let mut line = Line::from(vec![
        rex_mark(row),
        Span::raw("  "),
        Span::styled(connectors.to_string(), Style::new().fg(Color::DarkGray)),
        Span::styled(name.to_string(), Style::new().fg(Color::LightBlue)),
    ]);

    if let Some(stack) = row.stack() {
        line.push_span(Span::raw(" "));
        line.push_span(stack_mark(stack));
    }

    line
}

/// The number of `pr`, or a blank.
fn number(pr: Option<&Pr>) -> Span<'static> {
    match pr {
        Some(pr) => yellow_number(pr.number),
        None => Span::raw(""),
    }
}

/// `#{number}` in yellow.
fn yellow_number(number: u64) -> Span<'static> {
    Span::styled(format!("#{number}"), Style::new().fg(Color::Yellow))
}

/// The PR number of `row`, followed by one space and the submit mark when `row.to_submit`, else the action mark when `row.marked`.
fn pr_cell(row: &Row) -> Line<'static> {
    let mark = if row.to_submit {
        Some(submit_mark())
    } else {
        row.marked.then(action_mark)
    };

    marked_number(row.pr.as_ref(), mark)
}

/// The number of `pr`, or a blank, followed by one space and `mark`, if any.
fn marked_number(pr: Option<&Pr>, mark: Option<Span<'static>>) -> Line<'static> {
    let mut line = Line::from(number(pr));

    if let Some(mark) = mark {
        line.push_span(Span::raw(" "));
        line.push_span(mark);
    }

    line
}

/// The action mark, also the new PR mark: an orange triangle.
fn action_mark() -> Span<'static> {
    Span::styled("▲", Style::new().fg(ORANGE))
}

/// The submit mark: a magenta triangle.
fn submit_mark() -> Span<'static> {
    Span::styled("▲", Style::new().fg(Color::Magenta))
}

/// The title of `row`, or a blank.
fn row_title(row: &Row) -> Span<'static> {
    Span::raw(row.title().unwrap_or_default().to_string())
}

/// The CI state `ci`, or a blank.
fn ci(ci: Option<&Ci>) -> Span<'static> {
    match ci {
        None | Some(Ci::None) => Span::raw(""),
        Some(Ci::Passing) => Span::styled("passing", Style::new().fg(Color::Green)),
        Some(Ci::Pending) => Span::styled("running", Style::new().fg(Color::Yellow)),
        Some(Ci::Failing) => Span::styled("failing", Style::new().fg(Color::Red)),
    }
}

fn author(author: &str) -> Span<'static> {
    Span::styled(author.to_string(), Style::new().fg(Color::LightBlue))
}

/// The PR status `status`, or a blank.
fn status(status: Option<Status>) -> Span<'static> {
    match status {
        None => Span::raw(""),
        Some(Status::Draft) => Span::styled("draft", Style::new().fg(Color::DarkGray)),
        Some(Status::Approved) => Span::styled("approved", Style::new().fg(Color::Green)),
        Some(Status::ReviewRequested) => {
            Span::styled("review requested", Style::new().fg(Color::Yellow))
        }
        Some(Status::ToReview) => Span::raw("to review"),
        Some(Status::Merged) => Span::styled("merged", Style::new().fg(Color::Magenta)),
    }
}

/// The added lines and the deleted lines of `lines`, or two blanks.
fn diff(lines: Option<(u64, u64)>) -> (Span<'static>, Span<'static>) {
    let Some((additions, deletions)) = lines else {
        return (Span::raw(""), Span::raw(""));
    };

    (
        Span::styled(format!("+{additions}"), Style::new().fg(Color::Green)),
        Span::styled(format!("−{deletions}"), Style::new().fg(Color::Red)),
    )
}

/// Draws the footer in `area`: the error, the notice or the key list, with the version at the right end.
fn draw_footer(frame: &mut Frame, app: &App, area: Rect) {
    let version = Span::styled(
        format!(" v{BUILD_VERSION} "),
        Style::new().fg(Color::DarkGray),
    );

    let [left, right] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(length(version.width())),
    ])
    .areas(area);

    let line = match (app.error(), app.notice()) {
        (Some(error), _) => Line::styled(format!(" {error}"), Style::new().fg(Color::Red)),
        (None, Some(notice)) => Line::styled(format!(" {notice}"), Style::new().fg(Color::Green)),
        (None, None) => keys(key_list(app)),
    };

    frame.render_widget(Paragraph::new(line), left);
    frame.render_widget(Paragraph::new(version), right);
}

/// The keys of the help page while it is open, else of the issue modal while it is open, else of a filter in typing mode,
/// else of the active tab of pane 3 while it has the focus, else of the selected line.
fn key_list(app: &App) -> &'static [(&'static str, &'static str)] {
    let typing = [app.worktree_filter(), app.prs_filter(), app.issues_filter()]
        .into_iter()
        .flatten()
        .any(|filter| filter.typing);

    if app.help().is_some() {
        &HELP_KEYS
    } else if app.issue_modal().is_some() {
        &ISSUE_MODAL_KEYS
    } else if typing {
        &FILTER_KEYS
    } else if app.focus() == Pane::Prs && app.tab() == Tab::Prs {
        &PR_KEYS
    } else if app.focus() == Pane::Prs {
        &ISSUE_KEYS
    } else if app.focus() == Pane::Repos {
        &REPO_KEYS
    } else if matches!(app.selected_item(), Some(Item::Main(_))) {
        &MAIN_KEYS
    } else {
        &KEYS
    }
}

/// The key list `keys` of the footer, in blue, as `label: key` entries joined by ` | `.
fn keys(keys: &[(&'static str, &'static str)]) -> Line<'static> {
    let style = Style::new().fg(Color::Blue);
    let mut spans = vec![Span::raw(" ")];

    for (index, (key, label)) in keys.iter().enumerate() {
        if index > 0 {
            spans.push(Span::styled(" | ", style));
        }

        spans.push(Span::styled(format!("{label}: {key}"), style));
    }

    Line::from(spans)
}

/// Draws `dialog` in the center of the frame.
fn draw_dialog(frame: &mut Frame, dialog: &Dialog) {
    let lines = dialog_lines(dialog);
    let width = lines.iter().map(Line::width).max().unwrap_or(0);

    let [area] = Layout::horizontal([Constraint::Length(length(width) + 2)])
        .flex(Flex::Center)
        .areas(frame.area());
    let [area] = Layout::vertical([Constraint::Length(length(lines.len()) + 2)])
        .flex(Flex::Center)
        .areas(area);

    let block = frame_block(true);

    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

/// The lines of `dialog`: its question, its warning, if any, and its confirm keys.
fn dialog_lines(dialog: &Dialog) -> Vec<Line<'static>> {
    let text = Style::new().add_modifier(Modifier::BOLD);
    let warning = Style::new().fg(Color::Red).add_modifier(Modifier::BOLD);

    match dialog {
        Dialog::Delete {
            branch,
            unmerged,
            children,
            ..
        } => {
            let mut lines = vec![Line::styled(
                format!(" Delete the worktree {branch}? "),
                text,
            )];

            if *unmerged {
                lines.push(Line::styled(
                    format!(" {branch} is not merged. Its work will be lost. "),
                    warning,
                ));
            }

            if !children.is_empty() {
                lines.push(Line::styled(
                    format!(" Child worktrees to rebase after it: {} ", listed(children)),
                    Style::new().fg(ORANGE).add_modifier(Modifier::BOLD),
                ));
            }

            lines.push(Line::styled(CONFIRM, text));
            lines
        }
        Dialog::Reset(reset) => vec![
            Line::styled(
                format!(
                    " Reset {} to {} ({} -> {})? ",
                    reset.branch, reset.upstream, reset.from, reset.to
                ),
                text,
            ),
            Line::styled(
                " Uncommitted changes and local commits will be lost. ",
                warning,
            ),
            Line::styled(CONFIRM, text),
        ],
        Dialog::NewWorktree(new) => vec![
            Line::styled(
                match (new.issue, &new.parent) {
                    (Some(number), _) => format!(
                        " New worktree for #{number} in {}/{}: {}█ ",
                        new.org, new.repo, new.name
                    ),
                    (None, Some(parent)) => format!(
                        " New child of {} in {}/{}: {}█ ",
                        parent.branch, new.org, new.repo, new.name
                    ),
                    (None, None) => {
                        format!(" New worktree in {}/{}: {}█ ", new.org, new.repo, new.name)
                    }
                },
                text,
            ),
            Line::styled(" Create (Enter), Cancel (Esc) ", text),
        ],
    }
}

/// The first `MAX_CHILDREN` of `branches` without their authors, then the number of the others.
fn listed(branches: &[String]) -> String {
    let names: Vec<&str> = branches
        .iter()
        .take(MAX_CHILDREN)
        .map(|branch| without_author(branch))
        .collect();
    let names = names.join(", ");

    match branches.len().saturating_sub(MAX_CHILDREN) {
        0 => names,
        others => format!("{names} and {others} more"),
    }
}

/// Draws `help` in the center of the panes, with as many lines as fit above the footer.
fn draw_help(frame: &mut Frame, help: Help) {
    let lines = help_lines();
    let width = lines.iter().map(Line::width).max().unwrap_or(0);

    let shown = help::shown(frame.area().height);
    let top = help.top().min(help::line_count() - shown);

    let [panes, _footer] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(frame.area());
    let [area] = Layout::horizontal([Constraint::Length(length(width) + 4)])
        .flex(Flex::Center)
        .areas(panes);
    let [area] = Layout::vertical([Constraint::Length(length(shown) + 2)])
        .flex(Flex::Center)
        .areas(area);

    let block = frame_block(true)
        .title(Span::styled(" Help ", title_style(true)))
        .padding(Padding::horizontal(1));

    let page = Paragraph::new(lines).block(block).scroll((length(top), 0));

    frame.render_widget(Clear, area);
    frame.render_widget(page, area);
}

/// The lines of the help page: each section title, then its keys in one column and what they do in the next.
fn help_lines() -> Vec<Line<'static>> {
    let key_width = help::SECTIONS
        .iter()
        .flat_map(|section| section.keys)
        .map(|(key, _)| key.chars().count())
        .max()
        .unwrap_or(0);

    let mut lines = Vec::new();

    for (index, section) in help::SECTIONS.iter().enumerate() {
        if index > 0 {
            lines.push(Line::default());
        }

        lines.push(Line::styled(
            section.title,
            Style::new().add_modifier(Modifier::BOLD),
        ));

        for (key, text) in section.keys {
            lines.push(Line::from(vec![
                Span::styled(format!("  {key:<key_width$}"), Style::new().fg(Color::Cyan)),
                Span::raw(format!("  {text}")),
            ]));
        }
    }

    lines
}

/// Where the issue modal sits, its body lines and the number of body lines it shows.
struct IssueLayout {
    area: Rect,
    lines: Vec<String>,
    shown: usize,
}

impl IssueLayout {
    /// The first body line the modal shows when its last body line shows.
    fn end(&self) -> usize {
        self.lines.len().saturating_sub(self.shown)
    }
}

/// The layout of the issue modal of `issue` on the frame `area`: in the center of the panes, as wide as the panes up to `ISSUE_WIDTH`,
/// and as high as its body up to the height of the panes. Its body lines wrap to its inner width.
fn issue_layout(issue: &Issue, area: Rect) -> IssueLayout {
    let [panes, _footer] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(area);

    let width = panes.width.min(ISSUE_WIDTH);
    let lines = wrap(&issue.body, usize::from(width).saturating_sub(PANE_FRAME));
    let shown = lines
        .len()
        .max(1)
        .min(usize::from(panes.height.saturating_sub(2)));

    let [modal] = Layout::horizontal([Constraint::Length(width)])
        .flex(Flex::Center)
        .areas(panes);
    let [modal] = Layout::vertical([Constraint::Length(length(shown) + 2)])
        .flex(Flex::Center)
        .areas(modal);

    IssueLayout {
        area: modal,
        lines,
        shown,
    }
}

/// The first body line the issue modal of `issue` shows when its last body line shows on the frame `area`.
pub fn issue_end(issue: &Issue, area: Rect) -> usize {
    issue_layout(issue, area).end()
}

/// Draws `modal` in the center of the panes: `#{number} {title}` of its issue as its title, and its body from its line `top`.
fn draw_issue(frame: &mut Frame, modal: &IssueModal) {
    let issue = modal.issue();
    let layout = issue_layout(issue, frame.area());
    let top = modal.top().min(layout.end());

    let title = format!(" #{} {} ", issue.number, issue.title);
    let block = frame_block(true)
        .title(Span::styled(title, title_style(true)))
        .padding(Padding::horizontal(1));

    let lines: Vec<Line> = layout.lines.into_iter().map(Line::raw).collect();
    let body = Paragraph::new(lines).block(block).scroll((length(top), 0));

    frame.render_widget(Clear, layout.area);
    frame.render_widget(body, layout.area);
}

/// The lines of `text` wrapped at spaces to `width` cells, with `TAB_SPACES` for each tab and without control characters.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);

    text.lines()
        .flat_map(|line| {
            let line: String = line
                .replace('\t', TAB_SPACES)
                .chars()
                .filter(|char| !char.is_control())
                .collect();

            wrap_line(&line, width)
        })
        .collect()
}

/// The line `line` wrapped at spaces to `width` cells. A word wider than `width` breaks over several lines.
fn wrap_line(line: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();

    for (index, word) in line.split(' ').enumerate() {
        let wrapped = current.is_empty() && !lines.is_empty();
        let gap = if index == 0 || wrapped { "" } else { " " };

        if cells(&current) + gap.len() + cells(word) <= width {
            current.push_str(gap);
            current.push_str(word);

            continue;
        }

        if !current.is_empty() {
            lines.push(mem::take(&mut current));
        }

        for char in word.chars() {
            let mut buffer = [0; 4];
            let full = cells(&current) + cells(char.encode_utf8(&mut buffer)) > width;

            if full && !current.is_empty() {
                lines.push(mem::take(&mut current));
            }

            current.push(char);
        }
    }

    if !current.is_empty() || lines.is_empty() {
        lines.push(current);
    }

    lines
}

/// The cells `text` takes on the screen.
fn cells(text: &str) -> usize {
    Span::raw(text).width()
}

fn length(width: usize) -> u16 {
    u16::try_from(width).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::{Buffer, Cell};

    use std::collections::HashSet;
    use std::time::Instant;

    use super::*;
    use crate::app::{Action, Outcome};
    use crate::board::Board;
    use crate::branch::Reset;
    use crate::hidden::Hidden;
    use crate::model::{Review, WorktreeStats};

    const KEY_LIST: &str = "zed: e | intellij: i | lazygit: g | float: f | github: o | review: r | claude: c | refresh: R | delete: d | hide: h | hidden: H | active: a | terminal: w | dismiss: esc | reload: ⌘r | filter: / | help: ? | quit: q";

    const LEGEND_TEXT: &str =
        "○ idle  ○ working (blinks)  ● done  ● blocked  ▲ PR activity  ▲ review to submit";

    const HEADERS: [&str; 8] = [
        "Worktree", "PR", "Title", "CI", "Author", "Status", "+", "−",
    ];

    const USER: &str = "octonato";

    /// The 140×32 screen buffer that shows `app`, with working agent marks shown.
    fn buffer(app: &App) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(140, 32)).unwrap();
        terminal
            .draw(|frame| {
                draw(frame, app, Duration::ZERO);
            })
            .unwrap();

        terminal.backend().buffer().clone()
    }

    /// The cells of each line of `buffer`.
    fn cell_lines(buffer: &Buffer) -> impl Iterator<Item = &[Cell]> {
        buffer.content.chunks(usize::from(buffer.area.width))
    }

    fn text(cells: &[Cell]) -> String {
        cells.iter().map(Cell::symbol).collect()
    }

    /// The lines of the screen that shows `app`.
    fn render(app: &App) -> Vec<String> {
        cell_lines(&buffer(app)).map(text).collect()
    }

    /// The lines of the screen that shows `app` with a cell on the selected background.
    fn selected_lines(app: &App) -> Vec<String> {
        cell_lines(&buffer(app))
            .filter(|cells| cells.iter().any(|cell| cell.bg == SELECTED))
            .map(text)
            .collect()
    }

    /// The lines of `screen` that contain `text`.
    fn lines_with<'a>(screen: &'a [String], text: &str) -> Vec<&'a str> {
        screen
            .iter()
            .filter(|line| line.contains(text))
            .map(String::as_str)
            .collect()
    }

    /// The index of the only line of `screen` that contains `text`.
    fn index_of(screen: &[String], text: &str) -> usize {
        let indexes: Vec<usize> = (0..screen.len())
            .filter(|&index| screen[index].contains(text))
            .collect();

        assert_eq!(indexes.len(), 1, "{text} in {screen:#?}");

        indexes[0]
    }

    /// The only line of `screen` that contains `text`.
    fn line_with<'a>(screen: &'a [String], text: &str) -> &'a str {
        &screen[index_of(screen, text)]
    }

    /// The column of the first `text` in `line`, counted in characters.
    fn column(line: &str, text: &str) -> Option<usize> {
        line.find(text).map(|byte| line[..byte].chars().count())
    }

    /// The cell under the first character of `text`, on the only line of `buffer` that holds it.
    fn cell_of<'a>(buffer: &'a Buffer, text: &str) -> &'a Cell {
        let screen: Vec<String> = cell_lines(buffer).map(self::text).collect();

        let index = index_of(&screen, text);
        let start = column(&screen[index], text).unwrap();

        &cell_lines(buffer).nth(index).unwrap()[start]
    }

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn app(board: Option<Board>) -> App {
        let mut app = App::new(USER.to_string(), Hidden::default());

        if let Some(board) = board {
            app.set_board(board);
        }

        app
    }

    /// The open PR `number` titled `title` by `author` on `branch`, with no checks, no review and no lines.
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

    /// The unmarked row of `org/repo` on `branch`, with `pr`, no stats and no Rex session.
    fn row(org: &str, repo: &str, branch: &str, pr: Option<Pr>) -> Row {
        let author = pr
            .as_ref()
            .map_or(USER, |pr| pr.author.as_str())
            .to_string();

        Row {
            worktree: format!("/w/{branch}"),
            main: main(org, repo),
            org: org.to_string(),
            repo: repo.to_string(),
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

    /// The path of the main checkout of `org/repo`.
    fn main(org: &str, repo: &str) -> String {
        format!("/s/{org}/{repo}/main")
    }

    /// The repo row of `org/repo`, named after the repo, with no PR listing, no worktree, no terminal and no version.
    fn repo_row(org: &str, repo: &str) -> RepoRow {
        RepoRow {
            main: main(org, repo),
            org: org.to_string(),
            repo: repo.to_string(),
            github: format!("{org}/{repo}"),
            name: repo.to_string(),
            prs: None,
            worktrees: 0,
            branches: HashSet::new(),
            terminals: 0,
            version: None,
            new_prs: HashSet::new(),
        }
    }

    /// The repo row of `octonato/jam-factory`, with two open PRs, one checked out.
    fn jam_factory() -> RepoRow {
        RepoRow {
            name: "Jam Factory".to_string(),
            prs: Some(vec![
                Pr {
                    draft: true,
                    ci: Ci::Passing,
                    additions: 120,
                    deletions: 12,
                    ..pr(212, "Jam Board TUI", USER, "jb-tui")
                },
                Pr {
                    ci: Ci::Failing,
                    review: Review::Approved,
                    additions: 9,
                    deletions: 4,
                    ..pr(305, "Speed up the store", "bob", "bob/store")
                },
            ]),
            worktrees: 3,
            branches: HashSet::from(["jb-tui".to_string(), "fix-footer".to_string()]),
            terminals: 1,
            version: Some("v0.4.0".to_string()),
            ..repo_row("octonato", "jam-factory")
        }
    }

    /// A board with the rows of three repos. The row of the last repo holds someone else's PR.
    fn board() -> Board {
        let jb_tui = Row {
            marked: true,
            rex: true,
            ..row(
                "octonato",
                "jam-factory",
                "jb-tui",
                Some(Pr {
                    draft: true,
                    ci: Ci::Passing,
                    review: Review::ChangesRequested,
                    additions: 120,
                    deletions: 12,
                    ..pr(212, "Jam Board TUI", USER, "jb-tui")
                }),
            )
        };

        let fix_footer = Row {
            stats: Some(WorktreeStats {
                path: "/w/fix-footer".to_string(),
                title: Some("fix: footer keys".to_string()),
                additions: Some(7),
                deletions: Some(2),
                merged: true,
                stack: None,
            }),
            ..row("octonato", "jam-factory", "fix-footer", None)
        };

        let retry_budget = row(
            "acme",
            "foo",
            "retry-budget",
            Some(Pr {
                ci: Ci::Pending,
                review: Review::Approved,
                additions: 30,
                deletions: 4,
                ..pr(87, "Retry budget", USER, "retry-budget")
            }),
        );

        let rate_limit = row(
            "acme",
            "gateway",
            "alice/rate-limit",
            Some(Pr {
                ci: Ci::Failing,
                additions: 8,
                deletions: 3,
                review_requested: true,
                ..pr(4120, "Rate limit the gateway", "alice", "alice/rate-limit")
            }),
        );

        Board {
            worktrees: vec![jb_tui, fix_footer, retry_budget, rate_limit],
            repos: vec![
                jam_factory(),
                repo_row("acme", "foo"),
                repo_row("acme", "gateway"),
            ],
        }
    }

    /// `board`, with the agent states `agents` on the row of `branch`.
    fn with_agents(mut board: Board, branch: &str, agents: &[AgentState]) -> Board {
        for row in &mut board.worktrees {
            if row.branch == branch {
                row.agents = agents.to_vec();
            }
        }

        board
    }

    #[test]
    fn the_two_panes_show_their_titles() {
        let screen = render(&app(Some(board())));

        assert_eq!(lines_with(&screen, "[1]-Worktrees").len(), 1);
        assert_eq!(lines_with(&screen, "[2]-Repos").len(), 1);
        assert!(lines_with(&screen, "own work").is_empty());
        assert!(lines_with(&screen, "reviews").is_empty());
        assert!(index_of(&screen, "[1]-Worktrees") < index_of(&screen, "[2]-Repos"));
    }

    #[test]
    fn the_focused_pane_has_a_green_title_without_background() {
        let buffer = buffer(&app(Some(board())));

        let title = cell_of(&buffer, "[1]-Worktrees");
        assert_eq!(title.fg, Color::Green);
        assert_eq!(title.bg, Color::Reset);
        assert!(title.modifier.contains(Modifier::BOLD));

        let screen: Vec<String> = cell_lines(&buffer).map(text).collect();
        let corner = cell_lines(&buffer)
            .nth(index_of(&screen, "[1]-Worktrees"))
            .unwrap()[0]
            .clone();
        assert_eq!(corner.symbol(), "╭");
        assert_eq!(corner.fg, Color::Green);
    }

    #[test]
    fn the_unfocused_pane_has_a_default_title_and_border() {
        let buffer = buffer(&app(Some(board())));

        let title = cell_of(&buffer, "[2]-Repos");
        assert_eq!(title.fg, Color::Reset);
        assert_eq!(title.bg, Color::Reset);

        let screen: Vec<String> = cell_lines(&buffer).map(text).collect();
        let corner = cell_lines(&buffer)
            .nth(index_of(&screen, "[2]-Repos"))
            .unwrap()[0]
            .clone();
        assert_eq!(corner.symbol(), "╭");
        assert_eq!(corner.fg, Color::Reset);
    }

    #[test]
    fn popups_have_a_green_frame_on_the_default_background() {
        let mut help = app(Some(board()));
        help.key(press(KeyCode::Char('?')));

        let mut delete = app(Some(board()));
        delete.key(press(KeyCode::Char('d')));

        let page = buffer(&help);

        let cell = cell_of(&page, "Help");
        assert_eq!(cell.fg, Color::Green);
        assert_eq!(cell.bg, Color::Reset);
        assert!(cell.modifier.contains(Modifier::BOLD));

        assert_popup_frame(&page, "Help", 0);

        let buffer = buffer(&delete);
        assert_popup_frame(&buffer, "Delete the worktree jb-tui?", 1);

        let question = cell_of(&buffer, "Delete the worktree jb-tui?");
        assert_eq!(question.fg, Color::Reset);
        assert!(question.modifier.contains(Modifier::BOLD));
    }

    /// Asserts that the popup that holds `text`, `below` lines under its top border, has a green rounded corner and a default background.
    fn assert_popup_frame(buffer: &Buffer, text: &str, below: usize) {
        let screen: Vec<String> = cell_lines(buffer).map(self::text).collect();
        let lines: Vec<&[Cell]> = cell_lines(buffer).collect();

        let index = index_of(&screen, text);
        let top = index - below;
        let end = column(&screen[index], text).unwrap();

        let left = lines[top][..end]
            .iter()
            .rposition(|cell| cell.symbol() == "╭")
            .unwrap_or_else(|| panic!("no ╭ left of {text} in {}", screen[top]));

        let corner = &lines[top][left];
        assert_eq!(corner.fg, Color::Green, "{text}");
        assert_eq!(corner.bg, Color::Reset, "{text}");
        assert!(corner.modifier.contains(Modifier::BOLD), "{text}");

        assert_eq!(lines[top + 1][left + 1].bg, Color::Reset, "{text}");
    }

    #[test]
    fn loading_shows_in_every_pane() {
        let screen = render(&app(None));

        assert_eq!(lines_with(&screen, "[1]-Worktrees").len(), 1);
        assert_eq!(lines_with(&screen, "[2]-Repos").len(), 1);
        assert_eq!(lines_with(&screen, "[3]-PRs").len(), 1);
        assert_eq!(count(&screen, "Loading…"), 3);
    }

    /// The number of times `text` shows on `screen`.
    fn count(screen: &[String], text: &str) -> usize {
        screen.iter().map(|line| line.matches(text).count()).sum()
    }

    /// The lines of the Worktrees pane on `screen`, borders included.
    fn worktrees_pane(screen: &[String]) -> &[String] {
        &screen[..index_of(screen, "[2]-Repos")]
    }

    #[test]
    fn the_worktrees_pane_shows_the_header_row() {
        let screen = render(&app(Some(board())));

        let worktrees = index_of(&screen, "[1]-Worktrees");
        let repos = index_of(&screen, "[2]-Repos");
        let header = index_of(worktrees_pane(&screen), "Author");

        assert!(worktrees < header && header < repos, "{screen:#?}");

        let line = &screen[header];
        let columns: Vec<Option<usize>> = HEADERS.iter().map(|text| column(line, text)).collect();

        assert!(columns.iter().all(Option::is_some), "{line}");
        assert!(columns.is_sorted(), "{line}");
    }

    #[test]
    fn rows_sit_under_their_section_header() {
        let screen = render(&app(Some(board())));

        let jam_factory = index_of(&screen, "octonato/jam-factory");
        let jb_tui = index_of(&screen, "jb-tui");
        let fix_footer = index_of(&screen, "fix-footer");
        let foo = index_of(&screen, "acme/foo");
        let retry_budget = index_of(&screen, "retry-budget");
        let gateway = index_of(&screen, "acme/gateway");
        let rate_limit = index_of(&screen, "alice/rate-limit");

        assert!(jam_factory < jb_tui && jam_factory < fix_footer);
        assert!(jb_tui < foo && fix_footer < foo);
        assert!(foo < retry_budget);
        assert!(gateway < rate_limit);

        for (section, name, rows) in [
            (
                jam_factory,
                "octonato/jam-factory",
                vec![(jb_tui, "jb-tui"), (fix_footer, "fix-footer")],
            ),
            (foo, "acme/foo", vec![(retry_budget, "retry-budget")]),
            (
                gateway,
                "acme/gateway",
                vec![(rate_limit, "alice/rate-limit")],
            ),
        ] {
            let indent = column(&screen[section], name).map(|start| start + 3);

            for (row, branch) in rows {
                assert_eq!(column(&screen[row], branch), indent, "{branch}");
            }
        }
    }

    #[test]
    fn cells_show_the_spec_texts() {
        let screen = render(&app(Some(board())));

        let with_pr = line_with(&screen, "jb-tui");
        for text in [
            "#212",
            "Jam Board TUI",
            "passing",
            USER,
            "draft",
            "+120",
            "−12",
        ] {
            assert!(with_pr.contains(text), "{text} in {with_pr}");
        }

        let without_pr = line_with(&screen, "fix-footer");
        for text in ["fix: footer keys", USER, "+7", "−2"] {
            assert!(without_pr.contains(text), "{text} in {without_pr}");
        }
        assert!(!without_pr.contains('#'), "{without_pr}");

        let failing = line_with(&screen, "alice/rate-limit");
        assert!(failing.contains("failing"), "{failing}");
        assert!(failing.contains("alice"), "{failing}");

        let pending = line_with(&screen, "retry-budget");
        assert!(pending.contains("running"), "{pending}");
    }

    #[test]
    fn status_texts() {
        let mut board = board();
        board.worktrees.push(row(
            "acme",
            "gateway",
            "bob/cache",
            Some(Pr {
                review: Review::ChangesRequested,
                ..pr(4121, "Cache the routes", "bob", "bob/cache")
            }),
        ));

        let screen = render(&app(Some(board)));

        for (branch, status) in [
            ("retry-budget", "approved"),
            ("alice/rate-limit", "review requested"),
            ("bob/cache", "to review"),
            ("fix-footer", "merged"),
        ] {
            let line = line_with(&screen, branch);
            assert!(line.contains(status), "{status} in {line}");
        }
    }

    #[test]
    fn the_pr_number_is_yellow() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('2')));

        assert_eq!(cell_of(&buffer(&app), "#212").fg, Color::Yellow);
    }

    #[test]
    fn the_merged_status_stays_magenta() {
        let buffer = buffer(&app(Some(board())));
        let screen: Vec<String> = cell_lines(&buffer).map(text).collect();

        let index = index_of(&screen, "fix-footer");
        let start = column(&screen[index], "merged").unwrap();

        assert_eq!(
            cell_lines(&buffer).nth(index).unwrap()[start].fg,
            Color::Magenta
        );
    }

    #[test]
    fn blink_on_shows_the_first_half_of_each_cycle() {
        for millis in [0, 1499, 3000] {
            assert!(blink_on(Duration::from_millis(millis)), "{millis}");
        }

        for millis in [1500, 2999, 4500] {
            assert!(!blink_on(Duration::from_millis(millis)), "{millis}");
        }
    }

    #[test]
    fn each_agent_state_has_its_dot() {
        for (agent, blink, symbol, color) in [
            (AgentState::Blocked, true, "●", Some(ORANGE)),
            (AgentState::Blocked, false, "●", Some(ORANGE)),
            (AgentState::Done, true, "●", Some(Color::Green)),
            (AgentState::Done, false, "●", Some(Color::Green)),
            (AgentState::Working, true, "○", Some(Color::Green)),
            (AgentState::Working, false, " ", None),
            (AgentState::Idle, true, "○", Some(Color::Green)),
            (AgentState::Idle, false, "○", Some(Color::Green)),
        ] {
            let dots = agent_dots(&[agent], blink);

            assert_eq!(dots.spans.len(), 1, "{agent:?} {blink}");
            assert_eq!(dots.spans[0].content, symbol, "{agent:?} {blink}");
            assert_eq!(dots.spans[0].style.fg, color, "{agent:?} {blink}");
        }
    }

    #[test]
    fn dots_keep_their_order_and_stop_at_four() {
        use AgentState::{Blocked, Done, Idle, Working};

        let dots = agent_dots(&[Done, Blocked, Idle, Working, Idle, Blocked, Done], true);
        let colors: Vec<Option<Color>> = dots.spans.iter().map(|span| span.style.fg).collect();

        assert_eq!(dots.to_string(), "●●○○");
        assert_eq!(
            colors,
            [
                Some(Color::Green),
                Some(ORANGE),
                Some(Color::Green),
                Some(Color::Green),
            ]
        );
    }

    #[test]
    fn a_blank_working_dot_keeps_its_place() {
        let dots = agent_dots(&[AgentState::Working, AgentState::Blocked], false);

        assert_eq!(dots.to_string(), " ●");
    }

    #[test]
    fn the_session_column_keeps_its_width() {
        use AgentState::{Blocked, Done, Idle};

        let pr = |board: Board| {
            let screen = render(&app(Some(board)));

            column(line_with(&screen, "retry-budget"), "#87").unwrap()
        };

        let none = pr(board());
        let one = pr(with_agents(board(), "jb-tui", &[Done]));
        let five = pr(with_agents(
            board(),
            "fix-footer",
            &[Done, Blocked, Idle, Done, Idle],
        ));

        assert_eq!(none, one);
        assert_eq!(none, five);
    }

    #[test]
    fn the_rex_mark_sits_in_the_indent_and_the_agent_mark_follows_the_branch() {
        let screen = render(&app(Some(with_agents(
            board(),
            "jb-tui",
            &[AgentState::Done],
        ))));

        let section = column(
            line_with(&screen, "octonato/jam-factory"),
            "octonato/jam-factory",
        );
        let line = line_with(&screen, "jb-tui");
        let rex = column(line, "▶");
        let branch = column(line, "jb-tui").unwrap();
        let agent = column(line, "●").unwrap();
        let pr = column(line, "#212").unwrap();

        assert_eq!(rex, section, "{line}");
        assert!(branch < agent && agent < pr, "{line}");
        assert!(!line_with(&screen, "fix-footer").contains('▶'));
    }

    #[test]
    fn the_action_mark_follows_the_pr_number() {
        let buffer = buffer(&app(Some(board())));
        let screen: Vec<String> = cell_lines(&buffer).map(text).collect();

        let index = index_of(&screen, "jb-tui");
        let marked = &screen[index];
        assert!(marked.contains("#212 ▲"), "{marked}");

        let mark = column(marked, "▲").unwrap();
        let cells = cell_lines(&buffer).nth(index).unwrap();
        assert_eq!(cells[mark].fg, ORANGE);

        let unmarked = line_with(&screen, "retry-budget");
        assert!(unmarked.contains("#87"), "{unmarked}");
        assert!(!unmarked.contains('▲'), "{unmarked}");
    }

    #[test]
    fn the_submit_mark_is_magenta() {
        for marked in [false, true] {
            let mut board = board();
            board.worktrees[0].marked = marked;
            board.worktrees[0].to_submit = true;
            let buffer = buffer(&app(Some(board)));
            let screen: Vec<String> = cell_lines(&buffer).map(text).collect();

            let index = index_of(&screen, "jb-tui");
            let line = &screen[index];
            assert!(line.contains("#212 ▲"), "{line}");
            assert_eq!(line.matches('▲').count(), 1, "{line}");

            let mark = column(line, "▲").unwrap();
            let cells = cell_lines(&buffer).nth(index).unwrap();
            assert_eq!(cells[mark].fg, Color::Magenta, "marked: {marked}");
        }
    }

    #[test]
    fn the_worktrees_pane_shows_the_legend() {
        let buffer = buffer(&app(Some(board())));
        let screen: Vec<String> = cell_lines(&buffer).map(text).collect();

        let index = index_of(&screen, LEGEND_TEXT);
        let legend = &screen[index];
        assert_eq!(index + 1, index_of(&screen, "[2]-Repos"));
        assert!(legend.starts_with('╰'), "{legend}");

        let cells = cell_lines(&buffer).nth(index).unwrap();

        for (text, color) in [
            ("○ idle", Color::Green),
            ("○ working", Color::Green),
            ("● done", Color::Green),
            ("● blocked", ORANGE),
            ("▲ PR activity", ORANGE),
            ("▲ review to submit", Color::Magenta),
        ] {
            let glyph = column(legend, text).unwrap();

            assert_eq!(cells[glyph].fg, color, "{text}");
        }
    }

    #[test]
    fn a_hidden_row_grays_its_agent_mark() {
        let mut app = App::new(
            USER.to_string(),
            Hidden::new(["/w/retry-budget".to_string()]),
        );
        app.set_board(with_agents(
            board(),
            "retry-budget",
            &[AgentState::Blocked, AgentState::Done],
        ));
        app.key(press(KeyCode::Char('H')));

        let buffer = buffer(&app);
        let screen: Vec<String> = cell_lines(&buffer).map(text).collect();

        let index = index_of(&screen, "retry-budget");
        let mark = column(&screen[index], "●●").unwrap();
        let cells = cell_lines(&buffer).nth(index).unwrap();

        for dot in [mark, mark + 1] {
            assert_eq!(cells[dot].fg, Color::DarkGray);
        }
    }

    #[test]
    fn the_selection_starts_on_the_first_worktree_and_stops_on_main_lines() {
        let mut app = app(Some(board()));

        let selected = selected_lines(&app);
        assert_eq!(selected.len(), 1, "{selected:#?}");
        assert!(selected[0].contains("jb-tui"), "{}", selected[0]);

        app.key(press(KeyCode::Up));

        let selected = selected_lines(&app);
        assert_eq!(selected.len(), 1, "{selected:#?}");
        assert!(
            selected[0].contains("octonato/jam-factory"),
            "{}",
            selected[0]
        );

        app.key(press(KeyCode::Down));
        app.key(press(KeyCode::Down));
        app.key(press(KeyCode::Down));

        let selected = selected_lines(&app);
        assert_eq!(selected.len(), 1, "{selected:#?}");
        assert!(selected[0].contains("acme/foo"), "{}", selected[0]);
    }

    #[test]
    fn the_selected_line_keeps_its_cell_colors() {
        let buffer = buffer(&app(Some(board())));

        let branch = cell_of(&buffer, "jb-tui");
        assert_eq!(branch.bg, SELECTED);
        assert_eq!(branch.fg, Color::LightBlue);
        assert!(!branch.modifier.contains(Modifier::REVERSED));
        assert!(!branch.modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn the_unfocused_pane_shows_its_selected_line_in_bold() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('2')));

        let buffer = buffer(&app);

        let branch = cell_of(&buffer, "jb-tui");
        assert!(branch.modifier.contains(Modifier::BOLD));
        assert_eq!(branch.bg, Color::Reset);

        let screen: Vec<String> = cell_lines(&buffer).map(text).collect();
        let lines: Vec<&[Cell]> = cell_lines(&buffer).collect();

        let top = index_of(&screen, "[1]-Worktrees") + 1;
        let bottom = index_of(&screen, "[2]-Repos");
        let header = top + index_of(&screen[top..bottom], "Worktree");
        let title = column(&screen[header], "Title").unwrap();

        let bold: Vec<&String> = (top..bottom)
            .filter(|&index| index != header)
            .filter(|&index| lines[index][title].modifier.contains(Modifier::BOLD))
            .map(|index| &screen[index])
            .collect();

        assert_eq!(bold.len(), 1, "{bold:#?}");
        assert!(bold[0].contains("jb-tui"), "{}", bold[0]);
    }

    #[test]
    fn the_repos_pane_shows_the_counts_and_the_version() {
        let screen = render(&app(Some(board())));

        let header = line_with(&screen, "Terminals");
        let columns: Vec<Option<usize>> = REPO_HEADER
            .iter()
            .map(|text| column(header, text))
            .collect();

        assert!(columns.iter().all(Option::is_some), "{header}");
        assert!(columns.is_sorted(), "{header}");
        assert!(index_of(&screen, "[2]-Repos") < index_of(&screen, "Terminals"));

        let jam_factory = line_with(&screen, "v0.4.0");
        assert!(jam_factory.contains("Jam Factory"), "{jam_factory}");
        assert_eq!(end(jam_factory, "2"), end(header, "PRs"), "{jam_factory}");
        assert_eq!(
            end(jam_factory, "3"),
            end(header, "Worktrees"),
            "{jam_factory}"
        );
        assert_eq!(
            end(jam_factory, "1"),
            end(header, "Terminals"),
            "{jam_factory}"
        );

        let foo = line_with(&screen, " foo ");
        assert_eq!(end(foo, "0"), end(header, "Worktrees"), "{foo}");
    }

    #[test]
    fn the_repos_version_is_green() {
        assert_eq!(
            cell_of(&buffer(&app(Some(board()))), "v0.4.0").fg,
            Color::Green
        );
    }

    #[test]
    fn hidden_rows_and_their_lone_main_line_show_only_with_shift_h() {
        let mut app = App::new(
            USER.to_string(),
            Hidden::new(["/w/retry-budget".to_string()]),
        );
        app.set_board(board());

        let screen = render(&app);

        assert!(lines_with(&screen, "retry-budget").is_empty());
        assert!(lines_with(&screen, "acme/foo").is_empty());
        assert_eq!(lines_with(&screen, "jb-tui").len(), 1);

        app.key(press(KeyCode::Char('H')));

        let buffer = buffer(&app);
        let screen: Vec<String> = cell_lines(&buffer).map(text).collect();

        assert_eq!(lines_with(&screen, "acme/foo").len(), 1);

        let index = index_of(&screen, "retry-budget");
        let start = column(&screen[index], "retry-budget").unwrap();
        let cells = cell_lines(&buffer).nth(index).unwrap();

        assert_eq!(cells[start].fg, Color::DarkGray);
    }

    #[test]
    fn a_main_line_lists_the_keys_of_its_pane() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Up));

        let footer = render(&app).last().unwrap().clone();

        assert!(
            footer.contains(
                "PRs: enter | worktree: t | float: f | github: o | hidden: H | reload: ⌘r | help: ? | quit: q"
            ),
            "{footer}"
        );

        app.key(press(KeyCode::Char('2')));

        let footer = render(&app).last().unwrap().clone();

        assert!(
            footer.contains(
                "PRs: enter | worktree: t | float: f | github: o | hide: h | hidden: H | reload: ⌘r | help: ? | quit: q"
            ),
            "{footer}"
        );
    }

    #[test]
    fn a_hidden_repo_shows_only_with_shift_h_in_gray() {
        let mut app = App::new(
            USER.to_string(),
            Hidden::default().with_repos([main("octonato", "jam-factory")]),
        );
        app.set_board(board());

        assert!(lines_with(&render(&app), "v0.4.0").is_empty());
        assert_eq!(lines_with(&render(&app), "jb-tui").len(), 1);

        app.key(press(KeyCode::Char('H')));

        let buffer = buffer(&app);
        let screen: Vec<String> = cell_lines(&buffer).map(text).collect();

        let index = index_of(&screen, "v0.4.0");
        let cells = cell_lines(&buffer).nth(index).unwrap();

        for text in ["Jam Factory", "v0.4.0"] {
            let start = column(&screen[index], text).unwrap();

            assert_eq!(cells[start].fg, Color::DarkGray, "{text}");
        }
    }

    /// The text of the PRs pane on each line of `screen` from its title down, cut at the left border of the pane.
    fn prs_pane(screen: &[String]) -> Vec<String> {
        let title = index_of(screen, "[3]-PRs");
        let left = column(&screen[title], "[3]-PRs").unwrap() - 2;

        screen[title..]
            .iter()
            .map(|line| line.chars().skip(left).collect())
            .collect()
    }

    #[test]
    fn the_prs_pane_shows_the_prs_of_the_selected_repo() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('3')));

        let screen = render(&app);
        let pane = prs_pane(&screen);

        assert!(
            pane[0].contains("[3]-PRs - Issues · Jam Factory"),
            "{}",
            pane[0]
        );

        let header = &pane[1];
        let columns: Vec<Option<usize>> =
            PR_HEADER.iter().map(|text| column(header, text)).collect();
        assert!(columns.iter().all(Option::is_some), "{header}");
        assert!(columns.is_sorted(), "{header}");

        let other = line_with(&pane, "#305");
        for text in [
            "Speed up the store",
            "failing",
            "bob",
            "approved",
            "+9",
            "−4",
        ] {
            assert!(other.contains(text), "{text} in {other}");
        }
        assert!(!other.contains('●'), "{other}");
        assert!(lines_with(&pane, "#212").is_empty());

        let selected = selected_lines(&app);
        assert_eq!(selected.len(), 1, "{selected:#?}");
        assert!(selected[0].contains("#305"), "{}", selected[0]);

        let footer = screen.last().unwrap();
        assert!(
            footer.contains(
                "checkout: c | review: r | github: o | filter: / | reload: ⌘r | help: ? | quit: q"
            ),
            "{footer}"
        );
    }

    #[test]
    fn the_prs_pane_shows_loading_then_empty_texts() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('2')));
        app.key(press(KeyCode::Down));

        let pane = prs_pane(&render(&app));

        assert!(pane[0].contains("[3]-PRs - Issues · foo"), "{}", pane[0]);
        assert_eq!(lines_with(&pane, "Loading…").len(), 1);

        let mut listed = board();
        listed.repos[1].prs = Some(vec![]);
        app.set_board(listed);

        let pane = prs_pane(&render(&app));

        assert!(lines_with(&pane, "Loading…").is_empty());
        assert_eq!(lines_with(&pane, "No PRs").len(), 1);

        let mut held = board();
        held.repos[1].prs = Some(vec![pr(90, "Retry budget", USER, "retry-budget")]);
        held.repos[1].branches = HashSet::from(["retry-budget".to_string()]);
        app.set_board(held);

        let pane = prs_pane(&render(&app));

        assert!(lines_with(&pane, "#90").is_empty());
        assert_eq!(lines_with(&pane, "No PRs").len(), 1);
    }

    /// The open issue `number` titled `title` by `author`, assigned to `assignees`.
    fn issue(number: u64, title: &str, author: &str, assignees: &[&str]) -> Issue {
        Issue {
            number,
            title: title.to_string(),
            author: author.to_string(),
            assignees: assignees.iter().map(ToString::to_string).collect(),
            body: String::new(),
            url: format!("https://github.com/octonato/jam-factory/issues/{number}"),
            slug: format!("issue-{number}"),
        }
    }

    /// The outcome of a listing of `issues` in the main checkout of `octonato/jam-factory`.
    fn jam_factory_issues(issues: Vec<Issue>) -> Outcome {
        Outcome::Issues {
            main: main("octonato", "jam-factory"),
            issues,
        }
    }

    #[test]
    fn pane_3_highlights_its_active_tab() {
        let mut app = app(Some(board()));

        let buffer = self::buffer(&app);

        assert_eq!(cell_of(&buffer, "[3]-").fg, Color::Reset);
        assert_eq!(cell_of(&buffer, "PRs - Issues").fg, Color::Green);
        assert!(
            cell_of(&buffer, "PRs - Issues")
                .modifier
                .contains(Modifier::BOLD)
        );
        assert_eq!(cell_of(&buffer, "Issues · Jam").fg, Color::Reset);

        app.key(press(KeyCode::Char('3')));
        app.key(press(KeyCode::Char(']')));

        let buffer = self::buffer(&app);

        assert_eq!(cell_of(&buffer, "[3]-").fg, Color::Green);
        assert_eq!(cell_of(&buffer, "PRs - Issues").fg, Color::Reset);
        assert_eq!(cell_of(&buffer, "Issues · Jam").fg, Color::Green);
        assert!(
            cell_of(&buffer, "Issues · Jam")
                .modifier
                .contains(Modifier::BOLD)
        );
    }

    #[test]
    fn the_issues_tab_shows_the_issues_of_the_selected_repo() {
        let mut app = app(Some(board()));
        app.set_outcome(jam_factory_issues(vec![
            issue(41, "Add an Issues tab", "alice", &["bob", "carol"]),
            issue(42, "Fix the footer", "dora", &[]),
        ]));
        app.key(press(KeyCode::Char('3')));
        app.key(press(KeyCode::Char(']')));

        let buffer = self::buffer(&app);
        let screen: Vec<String> = cell_lines(&buffer).map(text).collect();
        let pane = prs_pane(&screen);

        assert!(
            pane[0].contains("[3]-PRs - Issues · Jam Factory"),
            "{}",
            pane[0]
        );

        let header = &pane[1];
        let columns: Vec<Option<usize>> = ISSUE_HEADER
            .iter()
            .map(|text| column(header, text))
            .collect();
        assert!(columns.iter().all(Option::is_some), "{header}");
        assert!(columns.is_sorted(), "{header}");

        let assigned = line_with(&pane, "#41");
        for text in ["Add an Issues tab", "alice", "bob, carol"] {
            assert!(assigned.contains(text), "{text} in {assigned}");
        }
        assert_eq!(
            column(assigned, "bob, carol"),
            column(header, "Assignees"),
            "{assigned}"
        );

        let unassigned = line_with(&pane, "#42");
        for text in ["Fix the footer", "dora"] {
            assert!(unassigned.contains(text), "{text} in {unassigned}");
        }
        assert!(lines_with(&pane, "#305").is_empty());

        assert_eq!(cell_of(&buffer, "#42").fg, Color::Yellow);

        let selected = selected_lines(&app);
        assert_eq!(selected.len(), 1, "{selected:#?}");
        assert!(selected[0].contains("#41"), "{}", selected[0]);

        let footer = screen.last().unwrap();
        assert!(
            footer.contains("worktree: t | github: o | filter: / | help: ? | quit: q"),
            "{footer}"
        );
    }

    #[test]
    fn the_issues_tab_shows_the_error_of_a_failed_listing() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('3')));
        app.key(press(KeyCode::Char(']')));
        app.set_outcome(Outcome::IssuesFailed {
            main: main("octonato", "jam-factory"),
            error: "gh: not logged in".to_string(),
        });
        app.key(press(KeyCode::Down));

        let pane = prs_pane(&render(&app));

        assert_eq!(lines_with(&pane, "gh: not logged in").len(), 1);
        assert!(lines_with(&pane, "Loading…").is_empty());
        assert_eq!(app.error(), None);
    }

    #[test]
    fn the_issues_tab_shows_loading_then_empty_texts() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('3')));
        app.key(press(KeyCode::Char(']')));

        let pane = prs_pane(&render(&app));

        assert_eq!(lines_with(&pane, "Loading…").len(), 1);
        assert!(lines_with(&pane, "#305").is_empty());

        app.set_outcome(jam_factory_issues(Vec::new()));

        let pane = prs_pane(&render(&app));

        assert!(lines_with(&pane, "Loading…").is_empty());
        assert_eq!(lines_with(&pane, "No issues").len(), 1);

        app.set_outcome(jam_factory_issues(vec![issue(
            41,
            "Add an Issues tab",
            "alice",
            &[],
        )]));
        app.key(press(KeyCode::Char('/')));
        for char in "zzz".chars() {
            app.key(press(KeyCode::Char(char)));
        }

        let screen = render(&app);
        let pane = prs_pane(&screen);

        assert_eq!(lines_with(&pane, "No matching issues").len(), 1);
        assert_eq!(lines_with(&pane, "/zzz█").len(), 1);
        assert!(screen.last().unwrap().contains("apply: enter | clear: esc"));
    }

    /// An app focused on the Issues tab of `octonato/jam-factory`, with the issue 41 of body `body` and the issue 42.
    fn issues_app(body: &str) -> App {
        let mut app = app(Some(board()));
        app.set_outcome(jam_factory_issues(vec![
            Issue {
                body: body.to_string(),
                ..issue(41, "Add an Issues tab", "alice", &[])
            },
            issue(42, "Fix the footer", "dora", &[]),
        ]));
        app.key(press(KeyCode::Char('3')));
        app.key(press(KeyCode::Char(']')));
        app
    }

    #[test]
    fn the_issue_modal_shows_the_title_and_the_wrapped_body() {
        let long = ["lorem"; 30].join(" ");
        let mut app = issues_app(&format!("The board needs a tab.\n\n{long}"));
        app.key(press(KeyCode::Enter));

        let buffer = buffer(&app);
        let screen: Vec<String> = cell_lines(&buffer).map(text).collect();

        assert_eq!(lines_with(&screen, " #41 Add an Issues tab ").len(), 1);
        assert_popup_frame(&buffer, "#41 Add an Issues tab", 0);

        let first = index_of(&screen, "The board needs a tab.");
        let wrapped = index_of(&screen, &["lorem"; 16].join(" "));

        assert_eq!(wrapped, first + 2);
        assert!(lines_with(&screen, &["lorem"; 17].join(" ")).is_empty());
        assert!(screen[wrapped + 1].contains(&["lorem"; 14].join(" ")));

        let footer = screen.last().unwrap();
        assert!(
            footer.contains("scroll: ↑↓ | github: o | close: esc"),
            "{footer}"
        );

        app.key(press(KeyCode::Esc));

        assert!(lines_with(&render(&app), "The board needs a tab.").is_empty());
    }

    #[test]
    fn a_short_screen_scrolls_the_issue_modal() {
        let body: Vec<String> = (1..=30).map(|line| format!("Body line {line}")).collect();
        let mut app = issues_app(&body.join("\n"));
        app.set_area(Rect::new(0, 0, 140, 12));
        app.key(press(KeyCode::Enter));

        let screen = render_sized(&app, 140, 12);

        assert_eq!(lines_with(&screen, "Body line 1 ").len(), 1);
        assert_eq!(lines_with(&screen, "Body line 9 ").len(), 1);
        assert!(lines_with(&screen, "Body line 10 ").is_empty());

        for _ in 0..30 {
            app.key(press(KeyCode::Down));
        }

        let screen = render_sized(&app, 140, 12);

        assert!(lines_with(&screen, "Body line 21 ").is_empty());
        assert_eq!(lines_with(&screen, "Body line 22 ").len(), 1);
        assert_eq!(lines_with(&screen, "Body line 30 ").len(), 1);
    }

    #[test]
    fn a_double_click_on_an_issue_opens_the_issue_modal() {
        let mut app = issues_app("");
        let first = Instant::now();

        assert_eq!(click_on(&mut app, "#42", first), None);
        assert!(app.issue_modal().is_none());

        assert_eq!(
            click_on(&mut app, "#42", first + Duration::from_millis(100)),
            None
        );
        assert_eq!(lines_with(&render(&app), " #42 Fix the footer ").len(), 1);
    }

    #[test]
    fn wrap_breaks_lines_at_spaces_and_long_words_over_lines() {
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
        assert_eq!(wrap("abcdefghij kl", 4), ["abcd", "efgh", "ij", "kl"]);
        assert_eq!(wrap("one  two", 3), ["one", "two"]);
        assert_eq!(wrap("日本語", 4), ["日本", "語"]);
        assert_eq!(wrap("a\r\n\n  b\tc", 10), ["a", "", "  b    c"]);
        assert!(wrap("", 10).is_empty());
    }

    #[test]
    fn the_worktrees_pane_takes_60_percent_and_the_bottom_row_40() {
        let screen = render_sized(&app(Some(board())), 140, 100);

        let worktrees = index_of(&screen, "[1]-Worktrees");
        let legend = index_of(&screen, LEGEND_TEXT);
        let bottom = index_of(&screen, "[2]-Repos");

        assert_eq!(worktrees, 0);
        assert_eq!(legend - worktrees + 1, 59);
        assert_eq!(bottom, legend + 1);
        assert!(screen[98].starts_with('╰'), "{}", screen[98]);
        assert_eq!(98 - bottom + 1, 40);
        assert!(screen[99].contains("zed: e"), "{}", screen[99]);
    }

    #[test]
    fn the_repos_and_prs_panes_sit_side_by_side() {
        let screen = render(&app(Some(board())));

        let top = index_of(&screen, "[2]-Repos");
        let line = &screen[top];
        let repos = column(line, "[2]-Repos").unwrap();
        let prs = column(line, "[3]-PRs").unwrap();
        assert!(repos < prs, "{line}");
        assert_eq!(index_of(&screen, "[3]-PRs"), top);

        let header = line_with(&screen, "Terminals");
        let version = end(header, "Version").unwrap();
        assert_eq!(column(line, "╮╭"), Some(version + 1), "{line}");
        assert!(line.ends_with('╮'), "{line}");
    }

    #[test]
    fn a_repo_with_new_prs_shows_an_orange_mark_after_its_count() {
        let mut board = board();
        board.repos[0].new_prs = HashSet::from([305]);
        let buffer = buffer(&app(Some(board)));
        let screen: Vec<String> = cell_lines(&buffer).map(text).collect();

        let header = line_with(&screen, "Terminals");
        let index = index_of(&screen, "v0.4.0");
        let line = &screen[index];
        assert!(line.contains("2 ▲"), "{line}");
        assert_eq!(end(line, "2"), end(header, "PRs"), "{line}");

        let mark = column(line, "▲").unwrap();
        let cells = cell_lines(&buffer).nth(index).unwrap();
        assert_eq!(cells[mark].fg, ORANGE);

        let foo = line_with(&screen, " foo ");
        assert!(!foo.contains('▲'), "{foo}");
    }

    #[test]
    fn a_new_pr_shows_an_orange_mark_after_its_number() {
        let mut board = board();
        board.repos[0].new_prs = HashSet::from([305]);
        board.repos[0]
            .prs
            .as_mut()
            .unwrap()
            .push(pr(318, "Add a pane", "carol", "carol/pane"));
        let buffer = buffer(&app(Some(board)));
        let screen: Vec<String> = cell_lines(&buffer).map(text).collect();

        let index = index_of(&screen, "#305");
        let new = &screen[index];
        assert!(new.contains("#305 ▲"), "{new}");

        let mark = column(new, "#305 ▲").unwrap() + 5;
        let cells = cell_lines(&buffer).nth(index).unwrap();
        assert_eq!(cells[mark].fg, ORANGE);

        let old = line_with(&screen, "#318");
        assert!(!old.contains("#318 ▲"), "{old}");
    }

    #[test]
    fn a_pr_shows_a_spinner_after_its_number_while_its_checkout_runs() {
        let mut board = board();
        board.repos[0].new_prs = HashSet::from([305]);
        let main = board.repos[0].main.clone();
        let mut app = app(Some(board));
        app.key(press(KeyCode::Char('3')));
        app.key(press(KeyCode::Char('c')));

        let running = render(&app);
        let line = line_with(&running, "#305");
        assert!(line.contains("#305 ◐"), "{line}");

        app.set_outcome(Outcome::CheckoutEnded { main, number: 305 });

        let ended = render(&app);
        let line = line_with(&ended, "#305");
        assert!(line.contains("#305 ▲"), "{line}");
    }

    #[test]
    fn the_checkout_mark_turns_every_frame() {
        for (millis, symbol) in [
            (0, "◐"),
            (249, "◐"),
            (250, "◓"),
            (500, "◑"),
            (750, "◒"),
            (1000, "◐"),
        ] {
            let mark = checkout_mark(Duration::from_millis(millis));

            assert_eq!(mark.content, symbol, "{millis}");
            assert_eq!(mark.style.fg, Some(Color::Cyan), "{millis}");
        }
    }

    #[test]
    fn the_new_worktree_dialog_shows_the_name() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('2')));
        app.key(press(KeyCode::Char('t')));
        app.key(press(KeyCode::Char('f')));
        app.key(press(KeyCode::Char('x')));

        let screen = render(&app);

        assert_eq!(
            lines_with(&screen, "New worktree in octonato/jam-factory: fx█").len(),
            1
        );
        assert_eq!(lines_with(&screen, "Create (Enter), Cancel (Esc)").len(), 1);
    }

    #[test]
    fn the_child_worktree_dialog_names_the_parent() {
        let mut app = app(Some(Board {
            worktrees: vec![row("octonato", "jam-factory", "jb-tui", None)],
            repos: vec![],
        }));
        app.key(press(KeyCode::Char('t')));
        app.key(press(KeyCode::Char('x')));

        let screen = render(&app);

        assert_eq!(
            lines_with(&screen, "New child of jb-tui in octonato/jam-factory: x█").len(),
            1
        );
    }

    #[test]
    fn columns_align_across_sections() {
        let screen = render(&app(Some(board())));

        let header = line_with(worktrees_pane(&screen), "Author");
        let pr = column(header, "PR");

        assert!(pr.is_some(), "{header}");
        assert_eq!(column(line_with(&screen, "jb-tui"), "#212"), pr);
        assert_eq!(column(line_with(&screen, "retry-budget"), "#87"), pr);
    }

    #[test]
    fn columns_align_across_rows() {
        let screen = render(&app(Some(board())));

        let marked = lines_with(&screen, "jb-tui")[0];
        let unmarked = lines_with(&screen, "fix-footer")[0];

        assert_eq!(column(marked, "octonato"), column(unmarked, "octonato"));
        assert_eq!(column(marked, "jb-tui"), column(unmarked, "fix-footer"));
    }

    /// The column after the end of the first `text` in `line`, counted in characters.
    fn end(line: &str, text: &str) -> Option<usize> {
        column(line, text).map(|start| start + text.chars().count())
    }

    #[test]
    fn diff_columns_align_on_the_right() {
        let screen = render(&app(Some(board())));

        let header = line_with(worktrees_pane(&screen), "Author");
        let jb_tui = line_with(&screen, "jb-tui");
        let fix_footer = line_with(&screen, "fix-footer");
        let retry_budget = line_with(&screen, "retry-budget");

        let added = end(jb_tui, "+120");
        assert_eq!(end(fix_footer, "+7"), added, "{fix_footer}");
        assert_eq!(end(retry_budget, "+30"), added, "{retry_budget}");
        assert_eq!(end(header, "+"), added, "{header}");

        let deleted = end(jb_tui, "−12");
        assert_eq!(end(fix_footer, "−2"), deleted, "{fix_footer}");
        assert_eq!(end(retry_budget, "−4"), deleted, "{retry_budget}");
        assert_eq!(end(header, "−"), deleted, "{header}");

        assert_eq!(
            column(jb_tui, "−12"),
            added.map(|added| added + 2),
            "{jb_tui}"
        );
    }

    /// The row of `branch` of `octonato/jam-factory` with the parent `parent` and the stack state `state`.
    fn stacked(branch: &str, parent: &str, state: StackState, commits: u64) -> Row {
        Row {
            parent: Some(parent.to_string()),
            stats: Some(WorktreeStats {
                stack: Some(StackStats { state, commits }),
                ..WorktreeStats::default()
            }),
            ..row("octonato", "jam-factory", branch, None)
        }
    }

    /// The board of one stack: `api`, its children `docs` and `ui`, and `tests` under `ui`.
    fn stack_board() -> Board {
        Board {
            worktrees: vec![
                stacked("me/pay.api", "main", StackState::Ahead, 3),
                stacked("me/pay.docs", "me/pay.api", StackState::Rebase, 2),
                stacked("me/pay.tests", "me/pay.ui", StackState::Waits, 0),
                stacked("me/pay.ui", "me/pay.api", StackState::InStep, 0),
            ],
            repos: vec![jam_factory()],
        }
    }

    #[test]
    fn a_stack_shows_as_a_tree_with_marks_under_its_stack_line() {
        let screen = render(&app(Some(stack_board())));
        let start = index_of(&screen, "╭ me/pay  4 worktrees · 1 to rebase");

        for (offset, text) in ["│ api ↑3", "│ ├ docs ↓2", "│ └ ui ✓", "╰   └ tests …"]
            .into_iter()
            .enumerate()
        {
            let line = &screen[start + 1 + offset];

            assert!(line.contains(text), "{text} in {line}");
        }
    }

    #[test]
    fn the_stack_marks_have_the_color_of_their_state() {
        let buffer = buffer(&app(Some(stack_board())));

        for (text, color) in [
            ("↑3", Color::Cyan),
            ("↓2", ORANGE),
            ("1 to rebase", ORANGE),
            ("├ docs", Color::DarkGray),
            ("docs", Color::LightBlue),
        ] {
            assert_eq!(cell_of(&buffer, text).fg, color, "{text}");
        }
    }

    #[test]
    fn the_legend_lists_the_stack_marks_only_with_a_stack() {
        let text = "✓ in step  ↓ to rebase  ↑ to sync  ✗ sync again  … waits for parent";

        let screen = |board: Board| render_sized(&app(Some(board)), 160, 32);

        assert_eq!(lines_with(&screen(stack_board()), text).len(), 1);
        assert!(lines_with(&screen(board()), "in step").is_empty());
    }

    #[test]
    fn the_delete_dialog_names_the_child_worktrees() {
        let mut app = app(Some(stack_board()));

        app.key(press(KeyCode::Char('d')));
        assert_eq!(
            lines_with(
                &render(&app),
                "Child worktrees to rebase after it: pay.docs, pay.ui"
            )
            .len(),
            1
        );

        app.key(press(KeyCode::Esc));
        app.key(press(KeyCode::Down));
        app.key(press(KeyCode::Char('d')));
        assert!(lines_with(&render(&app), "Child worktrees").is_empty());
    }

    #[test]
    fn a_long_list_of_children_ends_with_their_number() {
        let branches = |names: &[&str]| -> Vec<String> {
            names.iter().map(|name| format!("me/{name}")).collect()
        };

        assert_eq!(listed(&branches(&["a", "b", "c"])), "a, b, c");
        assert_eq!(
            listed(&branches(&["a", "b", "c", "d", "e"])),
            "a, b, c and 2 more"
        );
    }

    #[test]
    fn the_delete_dialog_warns_only_when_unmerged() {
        let mut app = app(Some(board()));

        app.key(press(KeyCode::Char('d')));
        let screen = render(&app);

        assert_eq!(lines_with(&screen, "Delete the worktree jb-tui?").len(), 1);
        assert_eq!(
            lines_with(&screen, "jb-tui is not merged. Its work will be lost.").len(),
            1
        );
        assert_eq!(lines_with(&screen, "Confirm (y), Cancel (n/Esc)").len(), 1);

        app.key(press(KeyCode::Esc));
        app.key(press(KeyCode::Down));
        app.key(press(KeyCode::Char('d')));
        let screen = render(&app);

        assert_eq!(
            lines_with(&screen, "Delete the worktree fix-footer?").len(),
            1
        );
        assert!(lines_with(&screen, "is not merged").is_empty());
    }

    #[test]
    fn the_reset_dialog_names_the_shas() {
        let mut app = app(Some(board()));

        app.set_outcome(Outcome::ConfirmReset(Reset {
            worktree: "/w/jb-tui".to_string(),
            branch: "jb-tui".to_string(),
            upstream: "origin/jb-tui".to_string(),
            from: "aaa1111".to_string(),
            to: "bbb2222".to_string(),
            target: "bbb2222fff".to_string(),
        }));
        let screen = render(&app);

        for text in [
            "Reset jb-tui to origin/jb-tui (aaa1111 -> bbb2222)?",
            "Uncommitted changes and local commits will be lost.",
            "Confirm (y), Cancel (n/Esc)",
        ] {
            assert_eq!(lines_with(&screen, text).len(), 1, "{text}");
        }
    }

    #[test]
    fn a_notice_replaces_the_keys() {
        let mut app = app(Some(board()));
        app.set_outcome(Outcome::Notice(
            "Already up to date with origin/jb-tui".to_string(),
        ));

        let footer = render(&app).last().unwrap().clone();

        assert!(
            footer.contains("Already up to date with origin/jb-tui"),
            "{footer}"
        );
        assert!(!footer.contains("dismiss: esc"), "{footer}");
    }

    #[test]
    fn empty_panes_show_their_texts() {
        let screen = render(&app(Some(Board::default())));

        assert_eq!(lines_with(&screen, "No worktrees").len(), 1);
        assert_eq!(lines_with(&screen, "No repos").len(), 1);
        assert_eq!(lines_with(&screen, "No PRs").len(), 1);
        assert!(lines_with(&screen, "Loading…").is_empty());
    }

    #[test]
    fn the_active_filter_marks_the_title_and_names_the_empty_pane() {
        let mut app = app(Some(board()));
        assert!(lines_with(&render(&app), "[1]-Worktrees · active").is_empty());

        app.key(press(KeyCode::Char('a')));

        let screen = render(&app);
        assert_eq!(lines_with(&screen, "[1]-Worktrees · active").len(), 1);
        assert_eq!(
            lines_with(&screen, "No worktrees with an agentic session").len(),
            1
        );
    }

    #[test]
    fn the_terminal_filter_marks_the_title_and_names_the_empty_pane() {
        let mut app = app(Some(board()));

        app.key(press(KeyCode::Char('w')));

        let screen = render(&app);
        assert_eq!(lines_with(&screen, "[1]-Worktrees · terminal ").len(), 1);
        assert_eq!(lines_with(&screen, "jb-tui").len(), 1);
        assert!(lines_with(&screen, "fix-footer").is_empty());

        app.key(press(KeyCode::Char('a')));

        let screen = render(&app);
        assert_eq!(
            lines_with(&screen, "[1]-Worktrees · active · terminal ").len(),
            1
        );
        assert_eq!(
            lines_with(
                &screen,
                "No worktrees with an agentic session and a Rex session"
            )
            .len(),
            1
        );
    }

    #[test]
    fn the_footer_shows_the_keys_and_the_version() {
        let screen = render_sized(&app(Some(board())), 240, 32);

        let footer = screen.last().unwrap();
        assert!(footer.contains(KEY_LIST), "{footer}");
        assert!(footer.contains("dismiss: esc"), "{footer}");
        assert!(
            footer.trim_end().ends_with(&format!("v{BUILD_VERSION}")),
            "{footer}"
        );
    }

    #[test]
    fn the_footer_keys_are_blue() {
        let buffer = buffer(&app(Some(board())));

        assert_eq!(cell_of(&buffer, "zed: e").fg, Color::Blue);
        assert_eq!(cell_of(&buffer, " | intellij").fg, Color::Blue);
    }

    #[test]
    fn an_error_replaces_the_keys() {
        let mut app = app(Some(board()));
        app.set_poll_error(Some(
            "jam-factory-server not reachable on port 7777".to_string(),
        ));

        let screen = render(&app);

        let footer = screen.last().unwrap();
        assert!(
            footer.contains("jam-factory-server not reachable on port 7777"),
            "{footer}"
        );
        assert!(!footer.contains("dismiss: esc"), "{footer}");
        assert!(footer.contains(&format!("v{BUILD_VERSION}")), "{footer}");
    }

    /// The `width`×`height` screen lines that show `app`, with working agent marks shown.
    fn render_sized(app: &App, width: u16, height: u16) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| {
                draw(frame, app, Duration::ZERO);
            })
            .unwrap();

        cell_lines(terminal.backend().buffer()).map(text).collect()
    }

    /// Draws `app`, then left-clicks the first character of `target` at `now`.
    fn click_on(app: &mut App, target: &str, now: Instant) -> Option<Action> {
        let mut terminal = Terminal::new(TestBackend::new(140, 32)).unwrap();
        let mut hits = Hits::default();

        terminal
            .draw(|frame| hits = draw(frame, app, Duration::ZERO))
            .unwrap();

        let screen: Vec<String> = cell_lines(terminal.backend().buffer()).map(text).collect();
        let row = index_of(&screen, target);
        let column = column(&screen[row], target).unwrap();

        app.set_hits(hits);
        app.click(
            u16::try_from(column).unwrap(),
            u16::try_from(row).unwrap(),
            now,
        )
    }

    #[test]
    fn clicking_a_worktree_row_selects_it() {
        let mut app = app(Some(board()));

        assert_eq!(click_on(&mut app, "fix-footer", Instant::now()), None);

        let selected = selected_lines(&app);
        assert_eq!(selected.len(), 1, "{selected:#?}");
        assert!(selected[0].contains("fix-footer"), "{}", selected[0]);
    }

    #[test]
    fn clicking_a_main_line_selects_it() {
        let mut app = app(Some(board()));

        assert_eq!(click_on(&mut app, "acme/gateway", Instant::now()), None);

        let selected = selected_lines(&app);
        assert_eq!(selected.len(), 1, "{selected:#?}");
        assert!(selected[0].contains("acme/gateway"), "{}", selected[0]);
    }

    #[test]
    fn clicking_the_other_pane_focuses_it() {
        let mut app = app(Some(board()));
        let mut terminal = Terminal::new(TestBackend::new(140, 32)).unwrap();
        let mut hits = Hits::default();

        terminal
            .draw(|frame| hits = draw(frame, &app, Duration::ZERO))
            .unwrap();

        assert_eq!(app.focus(), Pane::Worktrees);

        app.set_hits(hits);
        app.click(hits.repos.area.x + 2, hits.repos.area.y, Instant::now());

        assert_eq!(app.focus(), Pane::Repos);
    }

    #[test]
    fn a_double_click_acts_like_enter() {
        let mut app = app(Some(board()));
        let first = Instant::now();

        assert_eq!(click_on(&mut app, "fix-footer", first), None);

        let action = click_on(&mut app, "fix-footer", first + Duration::from_millis(100));
        assert!(matches!(action, Some(Action::Rex { .. })), "{action:?}");

        assert_eq!(
            click_on(&mut app, "fix-footer", first + Duration::from_millis(200)),
            None
        );
    }

    #[test]
    fn a_double_click_on_a_main_line_lists_its_prs() {
        let mut app = app(Some(board()));
        let first = Instant::now();

        click_on(&mut app, "acme/gateway", first);

        assert_eq!(
            click_on(&mut app, "acme/gateway", first + Duration::from_millis(100)),
            Some(Action::ListPrs {
                main: main("acme", "gateway"),
            })
        );
        assert_eq!(app.focus(), Pane::Prs);
        assert_eq!(
            app.selected_repo().map(|repo| repo.main.clone()),
            Some(main("acme", "gateway"))
        );
    }

    #[test]
    fn clicking_a_pr_selects_it_and_a_double_click_does_nothing() {
        let mut board = board();
        board.repos[0]
            .prs
            .as_mut()
            .unwrap()
            .push(pr(318, "Add a pane", "carol", "carol/pane"));
        let mut app = app(Some(board));
        let first = Instant::now();

        assert_eq!(click_on(&mut app, "#318", first), None);
        assert_eq!(app.focus(), Pane::Prs);
        assert_eq!(app.selected(Pane::Prs), Some(1));

        assert_eq!(
            click_on(&mut app, "#318", first + Duration::from_millis(100)),
            None
        );

        let selected = selected_lines(&app);
        assert_eq!(selected.len(), 1, "{selected:#?}");
        assert!(selected[0].contains("#318"), "{}", selected[0]);
    }

    #[test]
    fn two_slow_clicks_or_clicks_on_two_rows_are_no_double_click() {
        let mut app = app(Some(board()));
        let first = Instant::now();

        click_on(&mut app, "fix-footer", first);

        assert_eq!(
            click_on(&mut app, "fix-footer", first + Duration::from_secs(2)),
            None
        );
        assert_eq!(
            click_on(&mut app, "retry-budget", first + Duration::from_secs(2)),
            None
        );
        assert_eq!(
            click_on(&mut app, "fix-footer", first + Duration::from_secs(2)),
            None
        );
    }

    #[test]
    fn clicks_do_nothing_while_a_popup_is_open() {
        let mut app = app(Some(board()));
        let mut terminal = Terminal::new(TestBackend::new(140, 32)).unwrap();
        let mut hits = Hits::default();

        terminal
            .draw(|frame| hits = draw(frame, &app, Duration::ZERO))
            .unwrap();

        app.set_hits(hits);
        app.key(press(KeyCode::Char('?')));

        let first = Instant::now();
        let (column, row) = (hits.worktrees.rows.x, hits.worktrees.rows.y + 1);

        assert_eq!(app.click(column, row, first), None);
        assert_eq!(
            app.click(column, row, first + Duration::from_millis(100)),
            None
        );
        assert!(app.help().is_some());
        assert_eq!(app.selected(Pane::Worktrees), Some(1));
    }

    #[test]
    fn the_help_lines_match_the_line_count() {
        assert_eq!(help_lines().len(), help::line_count());
    }

    #[test]
    fn the_help_lists_every_section_and_key() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('?')));

        let screen = render_sized(&app, 140, 75);

        assert_eq!(lines_with(&screen, " Help ").len(), 1);

        for section in &help::SECTIONS {
            let title = format!("│ {} ", section.title);
            assert_eq!(lines_with(&screen, &title).len(), 1, "{title}");

            for (_, text) in section.keys {
                assert!(!lines_with(&screen, text).is_empty(), "{text}");
            }
        }

        let footer = screen.last().unwrap();
        assert!(footer.contains("scroll: ↑↓ | close: esc"), "{footer}");

        app.key(press(KeyCode::Esc));

        assert!(lines_with(&render(&app), " Help ").is_empty());
    }

    #[test]
    fn the_help_aligns_the_descriptions() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('?')));

        let screen = render_sized(&app, 140, 50);

        let zed = column(line_with(&screen, "Open in Zed"), "Open in Zed");
        let show = column(line_with(&screen, "Show this help"), "Show this help");
        let select = column(line_with(&screen, "Select a PR"), "Select a PR");

        assert!(zed.is_some());
        assert_eq!(show, zed);
        assert_eq!(select, zed);
    }

    #[test]
    fn the_help_shows_cyan_keys_under_bold_section_titles() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('?')));

        let buffer = buffer(&app);
        let screen: Vec<String> = cell_lines(&buffer).map(text).collect();
        let lines: Vec<&[Cell]> = cell_lines(&buffer).collect();

        let section = &help::SECTIONS[0];
        let (key, description) = section.keys[0];

        let index = index_of(&screen, description);
        let start = column(&screen[index], key).unwrap();
        assert_eq!(lines[index][start].fg, Color::Cyan, "{key}");

        let title = format!("│ {} ", section.title);
        let index = index_of(&screen, &title);
        let start = column(&screen[index], &title).unwrap() + 2;
        let cell = &lines[index][start];
        assert_eq!(cell.fg, Color::Reset, "{}", section.title);
        assert!(cell.modifier.contains(Modifier::BOLD), "{}", section.title);
    }

    #[test]
    fn a_short_screen_scrolls_the_help() {
        let mut app = app(Some(board()));
        app.set_area(Rect::new(0, 0, 140, 12));
        app.key(press(KeyCode::Char('?')));

        let screen = render_sized(&app, 140, 12);

        assert_eq!(lines_with(&screen, "│ Board ").len(), 1);
        assert!(lines_with(&screen, "│ PRs tab ").is_empty());
        assert!(screen.last().unwrap().contains("close: esc"));

        for _ in 0..help::line_count() {
            app.key(press(KeyCode::Down));
        }

        let screen = render_sized(&app, 140, 12);

        assert!(lines_with(&screen, "Show this help").is_empty());
        assert_eq!(lines_with(&screen, "│ Filter ").len(), 1);
        assert_eq!(
            lines_with(&screen, "Move the selection while typing").len(),
            1
        );
    }

    #[test]
    fn the_worktrees_filter_shows_its_bar_and_the_typing_footer() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('/')));
        for char in "rate".chars() {
            app.key(press(KeyCode::Char(char)));
        }

        let screen = render(&app);

        assert!(index_of(&screen, "/rate█") < index_of(&screen, "[2]-Repos"));
        assert_eq!(lines_with(&screen, "alice/rate-limit").len(), 1);
        assert!(lines_with(&screen, "jb-tui").is_empty());
        assert!(lines_with(&screen, "octonato/jam-factory").is_empty());

        let footer = screen.last().unwrap();
        assert!(footer.contains("apply: enter | clear: esc"), "{footer}");
        assert!(!footer.contains("zed: e"), "{footer}");

        app.key(press(KeyCode::Enter));
        let screen = render(&app);

        assert!(lines_with(&screen, "/rate█").is_empty());
        assert_eq!(lines_with(&screen, " /rate").len(), 1);
        assert!(screen.last().unwrap().contains("zed: e"));
    }

    #[test]
    fn the_worktrees_filter_without_a_match_shows_its_text_and_bar() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('/')));
        for char in "zzz".chars() {
            app.key(press(KeyCode::Char(char)));
        }

        let screen = render(&app);

        assert_eq!(lines_with(&screen, "No matching worktrees").len(), 1);
        assert_eq!(lines_with(&screen, "/zzz█").len(), 1);
    }

    #[test]
    fn the_prs_filter_shows_its_bar_and_the_typing_footer() {
        let mut board = board();
        board.repos[0]
            .prs
            .as_mut()
            .unwrap()
            .push(pr(318, "Add a pane", "carol", "carol/pane"));
        let mut app = app(Some(board));
        app.key(press(KeyCode::Char('3')));
        app.key(press(KeyCode::Char('/')));
        for char in "bob".chars() {
            app.key(press(KeyCode::Char(char)));
        }

        let screen = render(&app);
        let pane = prs_pane(&screen);

        assert_eq!(lines_with(&pane, "/bob█").len(), 1);
        assert_eq!(lines_with(&pane, "#305").len(), 1);
        assert!(lines_with(&pane, "#318").is_empty());
        assert!(screen.last().unwrap().contains("apply: enter | clear: esc"));

        app.key(press(KeyCode::Enter));
        let screen = render(&app);
        let pane = prs_pane(&screen);

        assert!(lines_with(&pane, "/bob█").is_empty());
        assert_eq!(lines_with(&pane, " /bob").len(), 1);
        assert!(
            screen
                .last()
                .unwrap()
                .contains("checkout: c | review: r | github: o | filter: / | reload: ⌘r")
        );
    }

    #[test]
    fn the_prs_pane_without_a_match_shows_its_text_and_bar() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('3')));
        app.key(press(KeyCode::Char('/')));
        for char in "zzz".chars() {
            app.key(press(KeyCode::Char(char)));
        }

        let pane = prs_pane(&render(&app));

        assert_eq!(lines_with(&pane, "No matching PRs").len(), 1);
        assert_eq!(lines_with(&pane, "/zzz█").len(), 1);
    }
}
