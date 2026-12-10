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

//! The drawing of the TUI: the Worktrees and Repos panes, the PRs modal, the footer, the dialogs and the help page.

use jam_board_core::version::BUILD_VERSION;
use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Padding, Paragraph, Row as TableRow, Table, TableState};

use crate::app::{App, Dialog, Pane, PrList, shown_prs};
use crate::board::{Item, RepoRow, Row, Status, pr_status};
use crate::filter::Filter;
use crate::help::{self, Help};
use crate::model::{Ci, Pr};

/// The keys the footer lists on a worktree row, with their labels.
const KEYS: [(&str, &str); 14] = [
    ("z", "zed"),
    ("i", "intellij"),
    ("g", "lazygit"),
    ("o", "board"),
    ("r", "review"),
    ("R", "refresh"),
    ("d", "delete"),
    ("h", "hide"),
    ("H", "hidden"),
    ("esc", "dismiss"),
    ("⌘r", "reload"),
    ("/", "filter"),
    ("?", "help"),
    ("q", "quit"),
];

/// The keys the footer lists on a main line, with their labels.
const MAIN_KEYS: [(&str, &str); 7] = [
    ("enter", "PRs"),
    ("t", "worktree"),
    ("o", "github"),
    ("H", "hidden"),
    ("⌘r", "reload"),
    ("?", "help"),
    ("q", "quit"),
];

/// The keys the footer lists while the PRs modal is open, with their labels.
const MODAL_KEYS: [(&str, &str); 6] = [
    ("c", "checkout"),
    ("r", "review"),
    ("o", "open"),
    ("/", "filter"),
    ("?", "help"),
    ("esc", "close"),
];

/// The keys the footer lists while the help page is open, with their labels.
const HELP_KEYS: [(&str, &str); 2] = [("↑↓", "scroll"), ("esc", "close")];

/// The keys the footer lists while a filter is in typing mode, with their labels.
const FILTER_KEYS: [(&str, &str); 2] = [("enter", "apply"), ("esc", "clear")];

/// The text of the quit dialog.
const QUIT: &str = " Quit jam-board-tui?  Confirm (q), Cancel (n/Esc) ";

/// The last line of the delete and reset dialogs.
const CONFIRM: &str = " Confirm (y), Cancel (n/Esc) ";

/// The color of the action mark.
const ORANGE: Color = Color::Rgb(255, 165, 0);

/// The header texts of the table columns of the Worktrees pane.
const HEADER: [&str; 10] = [
    "", "", "Worktree", "PR", "Title", "CI", "Author", "Status", "+", "−",
];

/// The index of the worktree column in the rows of the Worktrees pane.
const WORKTREE_COLUMN: usize = 2;

/// The index of the title column in the rows of the Worktrees pane.
const TITLE_COLUMN: usize = 4;

/// The index of the added lines column in the rows of the Worktrees pane. The deleted lines column follows it.
const ADDED_COLUMN: usize = 8;

/// The header texts of the table columns of the Repos pane.
const REPO_HEADER: [&str; 5] = ["Name", "PRs", "Worktrees", "Terminals", "Version"];

/// The index of the PRs column of the Repos pane. It and the next two columns align on the right.
const COUNT_COLUMN: usize = 1;

/// The index of the version column of the Repos pane.
const VERSION_COLUMN: usize = 4;

/// The header texts of the table columns of the PRs modal.
const PR_HEADER: [&str; 8] = ["", "PR", "Title", "CI", "Author", "Status", "+", "−"];

/// The index of the title column of the PRs modal.
const PR_TITLE_COLUMN: usize = 2;

/// The index of the added lines column of the PRs modal. The deleted lines column follows it.
const PR_ADDED_COLUMN: usize = 6;

/// Draws `app` on `frame`.
pub fn draw(frame: &mut Frame, app: &App) {
    let [worktrees, repos, footer] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(repos_height(app)),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    draw_pane(frame, app, Pane::Worktrees, worktrees);
    draw_pane(frame, app, Pane::Repos, repos);
    draw_footer(frame, app, footer);

    if let Some(modal) = app.modal() {
        draw_modal(frame, app, modal);
    }

    if let Some(dialog) = app.dialog() {
        draw_dialog(frame, dialog);
    }

    if let Some(help) = app.help() {
        draw_help(frame, help);
    }
}

/// The height of the Repos pane: its borders, its header and one line per repo, or its borders and one text line.
fn repos_height(app: &App) -> u16 {
    let lines = app
        .board()
        .filter(|board| !board.repos.is_empty())
        .map_or(1, |board| board.repos.len() + 1);

    length(lines + 2)
}

/// Draws `pane` in `area`: its lines, or its loading or empty text.
fn draw_pane(frame: &mut Frame, app: &App, pane: Pane, area: Rect) {
    let focused = app.focus() == pane;

    let block = Block::bordered()
        .title(Span::styled(
            format!(" {} ", title(pane)),
            title_style(focused),
        ))
        .border_style(border_style(focused))
        .padding(Padding::horizontal(1));

    if app.board().is_none() {
        draw_text(frame, block, "Loading…", area);
        return;
    }

    let filter = match pane {
        Pane::Worktrees => app.worktree_filter(),
        Pane::Repos => None,
    };
    let (block, area) = draw_filter(frame, block, filter, area);

    let items = app.items(pane);

    if items.is_empty() {
        draw_text(frame, block, empty(pane, filter.is_some()), area);
        return;
    }

    let table = match pane {
        Pane::Repos => Lines {
            header: header(&REPO_HEADER, |column| {
                (COUNT_COLUMN..VERSION_COLUMN).contains(&column)
            }),
            cells: items.iter().map(repo_cells).collect(),
            fill: None,
        },
        Pane::Worktrees => Lines {
            header: header(&HEADER, |column| column >= ADDED_COLUMN),
            cells: items
                .iter()
                .map(|item| item_cells(item, app.hidden().contains(item.path())))
                .collect(),
            fill: Some(TITLE_COLUMN),
        },
    };

    let selected = app.selected(pane).filter(|_| focused);

    draw_table(frame, block, table, selected, area);
}

/// The header and the cells of a table, with the column that fills the free width, if any.
struct Lines {
    header: Vec<Line<'static>>,
    cells: Vec<Vec<Line<'static>>>,
    fill: Option<usize>,
}

/// Draws the table `lines` in `block`, with the row `selected` highlighted.
fn draw_table(frame: &mut Frame, block: Block, lines: Lines, selected: Option<usize>, area: Rect) {
    let widths = widths(&lines.header, &lines.cells, lines.fill);

    let table = Table::new(lines.cells.into_iter().map(TableRow::new), widths)
        .header(TableRow::new(lines.header).style(Style::new().add_modifier(Modifier::BOLD)))
        .block(block)
        .column_spacing(2)
        .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED | Modifier::BOLD));

    let mut state = TableState::default().with_selected(selected);

    frame.render_stateful_widget(table, area, &mut state);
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

fn title(pane: Pane) -> &'static str {
    match pane {
        Pane::Worktrees => "[1] worktrees",
        Pane::Repos => "[2] repos",
    }
}

/// The text of `pane` without lines. `filtered` is whether a filter exists.
fn empty(pane: Pane, filtered: bool) -> &'static str {
    match (pane, filtered) {
        (Pane::Worktrees, true) => "No matching worktrees",
        (Pane::Worktrees, false) => "No worktrees",
        (Pane::Repos, _) => "No repos",
    }
}

fn title_style(focused: bool) -> Style {
    if focused {
        Style::new()
            .fg(Color::Black)
            .bg(Color::Magenta)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(Color::Magenta)
    }
}

fn border_style(focused: bool) -> Style {
    if focused {
        Style::new().fg(Color::Magenta).add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(Color::DarkGray)
    }
}

/// The cells of `item` in the Worktrees pane, all dark gray when `hidden`.
fn item_cells(item: &Item, hidden: bool) -> Vec<Line<'static>> {
    let mut cells = match item {
        Item::Main(repo) => main_cells(repo),
        Item::Worktree(row) => row_cells(row),
    };

    if hidden {
        for span in cells.iter_mut().flat_map(|line| line.spans.iter_mut()) {
            span.style = Style::new().fg(Color::DarkGray);
        }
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

/// The cells of a worktree row, in the order of `HEADER`.
fn row_cells(row: &Row) -> Vec<Line<'static>> {
    let (added, deleted) = diff(row.lines());

    [
        rex_mark(row),
        mark(row),
        branch(row),
        number(row.pr.as_ref()),
        row_title(row),
        ci(row.pr.as_ref().map(|pr| &pr.ci)),
        author(&row.author),
        status(row.status()),
        added,
        deleted,
    ]
    .into_iter()
    .enumerate()
    .map(|(column, span)| align(span.into(), column >= ADDED_COLUMN))
    .collect()
}

/// The cells of the line of `item` in the Repos pane, in the order of `REPO_HEADER`.
fn repo_cells(item: &Item) -> Vec<Line<'static>> {
    let Item::Main(repo) = item else {
        return Vec::new();
    };

    let prs = repo
        .prs
        .as_ref()
        .map_or_else(String::new, |prs| prs.len().to_string());

    vec![
        Line::styled(repo.name.clone(), Style::new().fg(Color::Cyan)),
        Line::raw(prs).right_aligned(),
        Line::raw(repo.worktrees.to_string()).right_aligned(),
        Line::raw(repo.terminals.to_string()).right_aligned(),
        Line::styled(
            repo.version.clone().unwrap_or_default(),
            Style::new().fg(Color::Magenta),
        ),
    ]
}

/// The cells of `pr` in the PRs modal, in the order of `PR_HEADER`. `checked_out` is whether a worktree holds its branch.
fn pr_cells(pr: &Pr, checked_out: bool) -> Vec<Line<'static>> {
    let (added, deleted) = diff(Some((pr.additions, pr.deletions)));

    [
        checkout_mark(checked_out),
        number(Some(pr)),
        Span::raw(pr.title.clone()),
        ci(Some(&pr.ci)),
        author(&pr.author),
        status(Some(pr_status(pr))),
        added,
        deleted,
    ]
    .into_iter()
    .enumerate()
    .map(|(column, span)| align(span.into(), column >= PR_ADDED_COLUMN))
    .collect()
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

            let widest = std::iter::once(header)
                .chain(rows.iter().map(Vec::as_slice))
                .filter_map(|cells| cells.get(column))
                .map(Line::width)
                .max()
                .unwrap_or(0);

            Constraint::Length(length(widest))
        })
        .collect()
}

/// The Rex mark of `row`: a green triangle, or a blank.
fn rex_mark(row: &Row) -> Span<'static> {
    if row.rex {
        Span::styled("▶", Style::new().fg(Color::Green))
    } else {
        Span::raw(" ")
    }
}

/// The action mark of `row`: an orange dot, or a blank.
fn mark(row: &Row) -> Span<'static> {
    if row.marked {
        Span::styled("●", Style::new().fg(ORANGE))
    } else {
        Span::raw(" ")
    }
}

/// The checkout mark of a PR: a green dot when `checked_out`, or a blank.
fn checkout_mark(checked_out: bool) -> Span<'static> {
    if checked_out {
        Span::styled("●", Style::new().fg(Color::Green))
    } else {
        Span::raw(" ")
    }
}

/// The indented branch of `row`, or its short sha when HEAD is detached.
fn branch(row: &Row) -> Span<'static> {
    Span::styled(format!("  {}", row.branch), Style::new().fg(Color::Cyan))
}

/// The number of `pr`, or a blank.
fn number(pr: Option<&Pr>) -> Span<'static> {
    match pr {
        Some(pr) => Span::styled(format!("#{}", pr.number), Style::new().fg(Color::Magenta)),
        None => Span::raw(""),
    }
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

/// The keys of the help page while it is open, else of a filter in typing mode, else of the PRs modal while it is open, else of the selected line.
fn key_list(app: &App) -> &'static [(&'static str, &'static str)] {
    let filter = match app.modal() {
        Some(modal) => modal.filter(),
        None => app.worktree_filter(),
    };

    if app.help().is_some() {
        &HELP_KEYS
    } else if filter.is_some_and(|filter| filter.typing) {
        &FILTER_KEYS
    } else if app.modal().is_some() {
        &MODAL_KEYS
    } else if matches!(app.selected_item(), Some(Item::Main(_))) {
        &MAIN_KEYS
    } else {
        &KEYS
    }
}

/// The key list `keys` of the footer, with each key highlighted.
fn keys(keys: &[(&'static str, &'static str)]) -> Line<'static> {
    let mut spans = vec![Span::raw(" ")];

    for (index, (key, label)) in keys.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }

        spans.push(Span::styled(*key, Style::new().fg(Color::Magenta)));
        spans.push(Span::raw(format!(" {label}")));
    }

    Line::from(spans)
}

/// Draws `modal` over the panes: the open PRs of its repo that its filter matches, or its loading or empty text.
fn draw_modal(frame: &mut Frame, app: &App, modal: &PrList) {
    let Some(repo) = app.board().and_then(|board| board.repo(&modal.main)) else {
        return;
    };

    let [area] = Layout::horizontal([Constraint::Percentage(90)])
        .flex(Flex::Center)
        .areas(frame.area());
    let [area] = Layout::vertical([Constraint::Percentage(70)])
        .flex(Flex::Center)
        .areas(area);

    let shown = shown_prs(repo, modal.filter());

    let count = repo
        .prs
        .as_ref()
        .map_or_else(String::new, |prs| match modal.filter() {
            Some(_) => format!(" ({}/{})", shown.len(), prs.len()),
            None => format!(" ({})", prs.len()),
        });

    let block = Block::bordered()
        .title(Span::styled(
            format!(" PRs {}/{}{count} ", repo.org, repo.repo),
            title_style(true),
        ))
        .border_style(border_style(true))
        .padding(Padding::horizontal(1))
        .style(Style::new().bg(Color::Black));

    frame.render_widget(Clear, area);

    let (block, area) = draw_filter(frame, block, modal.filter(), area);

    match &repo.prs {
        None => return draw_text(frame, block, "Loading…", area),
        Some(prs) if prs.is_empty() => return draw_text(frame, block, "No open PRs", area),
        Some(_) if shown.is_empty() => return draw_text(frame, block, "No matching PRs", area),
        Some(_) => {}
    }

    let lines = Lines {
        header: header(&PR_HEADER, |column| column >= PR_ADDED_COLUMN),
        cells: shown
            .iter()
            .map(|pr| pr_cells(pr, repo.branches.contains(&pr.branch)))
            .collect(),
        fill: Some(PR_TITLE_COLUMN),
    };

    draw_table(frame, block, lines, modal.selected(), area);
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

    let block = Block::bordered()
        .border_style(Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD))
        .style(Style::new().bg(Color::Black));

    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

/// The lines of `dialog`: its question, its warning, if any, and its confirm keys.
fn dialog_lines(dialog: &Dialog) -> Vec<Line<'static>> {
    let text = Style::new().fg(Color::White).add_modifier(Modifier::BOLD);
    let warning = Style::new().fg(Color::Red).add_modifier(Modifier::BOLD);

    match dialog {
        Dialog::Quit => vec![Line::styled(QUIT, text)],
        Dialog::Delete {
            branch, unmerged, ..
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
                format!(" New worktree in {}/{}: {}█ ", new.org, new.repo, new.name),
                text,
            ),
            Line::styled(" Create (Enter), Cancel (Esc) ", text),
        ],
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

    let block = Block::bordered()
        .title(Span::styled(" Help ", title_style(true)))
        .border_style(border_style(true))
        .padding(Padding::horizontal(1))
        .style(Style::new().bg(Color::Black));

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
            Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        ));

        for (key, text) in section.keys {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  {key:<key_width$}"),
                    Style::new().fg(Color::Magenta),
                ),
                Span::raw(format!("  {text}")),
            ]));
        }
    }

    lines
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

    use super::*;
    use crate::app::Outcome;
    use crate::board::Board;
    use crate::branch::Reset;
    use crate::hidden::Hidden;
    use crate::model::{Review, WorktreeStats};

    const KEY_LIST: &str = "z zed  i intellij  g lazygit  o board  r review  R refresh  d delete  h hide  H hidden  esc dismiss  ⌘r reload  / filter  ? help  q quit";

    const QUIT_TEXT: &str = " Quit jam-board-tui?  Confirm (q), Cancel (n/Esc) ";

    const HEADERS: [&str; 8] = [
        "Worktree", "PR", "Title", "CI", "Author", "Status", "+", "−",
    ];

    const USER: &str = "octonato";

    /// The 140×32 screen buffer that shows `app`.
    fn buffer(app: &App) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(140, 32)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();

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

    /// The lines of the screen that shows `app` with a reversed cell.
    fn reversed_lines(app: &App) -> Vec<String> {
        cell_lines(&buffer(app))
            .filter(|cells| {
                cells
                    .iter()
                    .any(|cell| cell.modifier.contains(Modifier::REVERSED))
            })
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
            pr,
            author,
            stats: None,
            marked: false,
            rex: false,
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
            }),
            ..row("octonato", "jam-factory", "fix-footer", None)
        };

        let retry_budget = row(
            "akka",
            "sdk",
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
            "akka",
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
                repo_row("akka", "sdk"),
                repo_row("akka", "gateway"),
            ],
        }
    }

    #[test]
    fn the_two_panes_show_their_titles() {
        let screen = render(&app(Some(board())));

        assert_eq!(lines_with(&screen, "[1] worktrees").len(), 1);
        assert_eq!(lines_with(&screen, "[2] repos").len(), 1);
        assert!(lines_with(&screen, "own work").is_empty());
        assert!(lines_with(&screen, "reviews").is_empty());
        assert!(index_of(&screen, "[1] worktrees") < index_of(&screen, "[2] repos"));
    }

    #[test]
    fn loading_shows_in_both_panes() {
        let screen = render(&app(None));

        assert_eq!(lines_with(&screen, "[1] worktrees").len(), 1);
        assert_eq!(lines_with(&screen, "[2] repos").len(), 1);
        assert_eq!(lines_with(&screen, "Loading…").len(), 2);
    }

    #[test]
    fn the_worktrees_pane_shows_the_header_row() {
        let screen = render(&app(Some(board())));

        let worktrees = index_of(&screen, "[1] worktrees");
        let repos = index_of(&screen, "[2] repos");
        let header = index_of(&screen, "Author");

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
        let sdk = index_of(&screen, "akka/sdk");
        let retry_budget = index_of(&screen, "retry-budget");
        let gateway = index_of(&screen, "akka/gateway");
        let rate_limit = index_of(&screen, "alice/rate-limit");

        assert!(jam_factory < jb_tui && jam_factory < fix_footer);
        assert!(jb_tui < sdk && fix_footer < sdk);
        assert!(sdk < retry_budget);
        assert!(gateway < rate_limit);

        for (section, name, rows) in [
            (
                jam_factory,
                "octonato/jam-factory",
                vec![(jb_tui, "jb-tui"), (fix_footer, "fix-footer")],
            ),
            (sdk, "akka/sdk", vec![(retry_budget, "retry-budget")]),
            (
                gateway,
                "akka/gateway",
                vec![(rate_limit, "alice/rate-limit")],
            ),
        ] {
            let indent = column(&screen[section], name).map(|start| start + 2);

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
            "akka",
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
    fn rex_mark_comes_before_the_action_mark() {
        let screen = render(&app(Some(board())));

        let line = line_with(&screen, "jb-tui");
        let rex = column(line, "▶").unwrap();
        let mark = column(line, "●").unwrap();
        let branch = column(line, "jb-tui").unwrap();

        assert!(rex < mark && mark < branch, "{line}");
        assert!(!line_with(&screen, "fix-footer").contains('▶'));
    }

    #[test]
    fn the_selection_starts_on_the_first_worktree_and_stops_on_main_lines() {
        let mut app = app(Some(board()));

        let reversed = reversed_lines(&app);
        assert_eq!(reversed.len(), 1, "{reversed:#?}");
        assert!(reversed[0].contains("jb-tui"), "{}", reversed[0]);

        app.key(press(KeyCode::Up));

        let reversed = reversed_lines(&app);
        assert_eq!(reversed.len(), 1, "{reversed:#?}");
        assert!(
            reversed[0].contains("octonato/jam-factory"),
            "{}",
            reversed[0]
        );

        app.key(press(KeyCode::Down));
        app.key(press(KeyCode::Down));
        app.key(press(KeyCode::Down));

        let reversed = reversed_lines(&app);
        assert_eq!(reversed.len(), 1, "{reversed:#?}");
        assert!(reversed[0].contains("akka/sdk"), "{}", reversed[0]);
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
        assert!(index_of(&screen, "[2] repos") < index_of(&screen, "Terminals"));

        let jam_factory = line_with(&screen, "Jam Factory");
        assert!(jam_factory.contains("v0.4.0"), "{jam_factory}");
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

        let sdk = lines_with(&screen, "sdk")
            .into_iter()
            .find(|line| !line.contains("akka/sdk"))
            .unwrap();
        assert_eq!(end(sdk, "0"), end(header, "Worktrees"), "{sdk}");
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
        assert!(lines_with(&screen, "akka/sdk").is_empty());
        assert_eq!(lines_with(&screen, "jb-tui").len(), 1);

        app.key(press(KeyCode::Char('H')));

        let buffer = buffer(&app);
        let screen: Vec<String> = cell_lines(&buffer).map(text).collect();

        assert_eq!(lines_with(&screen, "akka/sdk").len(), 1);

        let index = index_of(&screen, "retry-budget");
        let start = column(&screen[index], "retry-budget").unwrap();
        let cells = cell_lines(&buffer).nth(index).unwrap();

        assert_eq!(cells[start].fg, Color::DarkGray);
    }

    #[test]
    fn a_main_line_lists_its_keys() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('2')));

        let footer = render(&app).last().unwrap().clone();

        assert!(
            footer.contains("enter PRs  t worktree  o github  H hidden  ⌘r reload  ? help  q quit"),
            "{footer}"
        );
    }

    #[test]
    fn the_prs_modal_shows_the_prs_of_its_repo() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('2')));
        app.key(press(KeyCode::Enter));

        let screen = render(&app);

        let title = index_of(&screen, "PRs octonato/jam-factory (2)");
        let modal = &screen[title..];

        let header = &modal[1];
        let columns: Vec<Option<usize>> = ["PR", "Title", "CI", "Author", "Status", "+", "−"]
            .iter()
            .map(|text| column(header, text))
            .collect();
        assert!(columns.iter().all(Option::is_some), "{header}");
        assert!(columns.is_sorted(), "{header}");

        let checked_out = line_with(modal, "#212");
        for text in [
            "●",
            "Jam Board TUI",
            "passing",
            USER,
            "draft",
            "+120",
            "−12",
        ] {
            assert!(checked_out.contains(text), "{text} in {checked_out}");
        }

        let other = line_with(modal, "#305");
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

        let reversed = reversed_lines(&app);
        assert!(
            reversed.iter().any(|line| line.contains("#212")),
            "{reversed:#?}"
        );
        assert!(
            !reversed.iter().any(|line| line.contains("#305")),
            "{reversed:#?}"
        );

        let footer = screen.last().unwrap();
        assert!(
            footer.contains("c checkout  r review  o open  / filter  ? help  esc close"),
            "{footer}"
        );
    }

    #[test]
    fn the_prs_modal_without_a_listing_is_loading() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('2')));
        app.key(press(KeyCode::Down));
        app.key(press(KeyCode::Enter));

        let screen = render(&app);

        assert_eq!(lines_with(&screen, "PRs akka/sdk").len(), 1);
        assert_eq!(lines_with(&screen, "Loading…").len(), 1);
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
    fn columns_align_across_sections() {
        let screen = render(&app(Some(board())));

        let header = lines_with(&screen, "Worktree")[0];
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

        let header = lines_with(&screen, "Worktree")[0];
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
        assert!(!footer.contains("esc dismiss"), "{footer}");
    }

    #[test]
    fn empty_panes_show_their_texts() {
        let screen = render(&app(Some(Board::default())));

        assert_eq!(lines_with(&screen, "No worktrees").len(), 1);
        assert_eq!(lines_with(&screen, "No repos").len(), 1);
        assert!(lines_with(&screen, "Loading…").is_empty());
    }

    #[test]
    fn the_footer_shows_the_keys_and_the_version() {
        let screen = render_sized(&app(Some(board())), 160, 32);

        let footer = screen.last().unwrap();
        assert!(footer.contains(KEY_LIST), "{footer}");
        assert!(footer.contains("esc dismiss"), "{footer}");
        assert!(
            footer.trim_end().ends_with(&format!("v{BUILD_VERSION}")),
            "{footer}"
        );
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
        assert!(!footer.contains("esc dismiss"), "{footer}");
        assert!(footer.contains(&format!("v{BUILD_VERSION}")), "{footer}");
    }

    /// The `width`×`height` screen lines that show `app`.
    fn render_sized(app: &App, width: u16, height: u16) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();

        cell_lines(terminal.backend().buffer()).map(text).collect()
    }

    #[test]
    fn the_help_lines_match_the_line_count() {
        assert_eq!(help_lines().len(), help::line_count());
    }

    #[test]
    fn the_help_lists_every_section_and_key() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('?')));

        let screen = render_sized(&app, 140, 48);

        assert_eq!(lines_with(&screen, " Help ").len(), 1);

        for section in &help::SECTIONS {
            let title = format!("│ {} ", section.title);
            assert_eq!(lines_with(&screen, &title).len(), 1, "{title}");

            for (_, text) in section.keys {
                assert!(!lines_with(&screen, text).is_empty(), "{text}");
            }
        }

        let footer = screen.last().unwrap();
        assert!(footer.contains("↑↓ scroll  esc close"), "{footer}");

        app.key(press(KeyCode::Esc));

        assert!(lines_with(&render(&app), " Help ").is_empty());
    }

    #[test]
    fn the_help_aligns_the_descriptions() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('?')));

        let screen = render_sized(&app, 140, 40);

        let zed = column(line_with(&screen, "Open in Zed"), "Open in Zed");
        let quit = column(line_with(&screen, "Quit, after"), "Quit, after");
        let close = column(line_with(&screen, "  Close"), "Close");

        assert!(zed.is_some());
        assert_eq!(quit, zed);
        assert_eq!(close, zed);
    }

    #[test]
    fn a_short_screen_scrolls_the_help() {
        let mut app = app(Some(board()));
        app.set_height(12);
        app.key(press(KeyCode::Char('?')));

        let screen = render_sized(&app, 140, 12);

        assert_eq!(lines_with(&screen, "│ Board ").len(), 1);
        assert!(lines_with(&screen, "│ PRs modal ").is_empty());
        assert!(screen.last().unwrap().contains("esc close"));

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
    fn the_quit_dialog_shows_its_text() {
        let mut app = app(Some(board()));

        assert!(lines_with(&render(&app), QUIT_TEXT).is_empty());

        app.key(press(KeyCode::Char('q')));

        assert_eq!(lines_with(&render(&app), QUIT_TEXT).len(), 1);
    }

    #[test]
    fn the_worktrees_filter_shows_its_bar_and_the_typing_footer() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('/')));
        for char in "rate".chars() {
            app.key(press(KeyCode::Char(char)));
        }

        let screen = render(&app);

        assert!(index_of(&screen, "/rate█") < index_of(&screen, "[2] repos"));
        assert_eq!(lines_with(&screen, "alice/rate-limit").len(), 1);
        assert!(lines_with(&screen, "jb-tui").is_empty());
        assert!(lines_with(&screen, "octonato/jam-factory").is_empty());

        let footer = screen.last().unwrap();
        assert!(footer.contains("enter apply  esc clear"), "{footer}");
        assert!(!footer.contains("z zed"), "{footer}");

        app.key(press(KeyCode::Enter));
        let screen = render(&app);

        assert!(lines_with(&screen, "/rate█").is_empty());
        assert_eq!(lines_with(&screen, " /rate").len(), 1);
        assert!(screen.last().unwrap().contains("z zed"));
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
    fn the_prs_modal_filter_shows_its_bar_its_count_and_the_typing_footer() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('2')));
        app.key(press(KeyCode::Enter));
        app.key(press(KeyCode::Char('/')));
        for char in "bob".chars() {
            app.key(press(KeyCode::Char(char)));
        }

        let screen = render(&app);
        let modal = &screen[index_of(&screen, "PRs octonato/jam-factory (1/2)")..];

        assert_eq!(lines_with(modal, "/bob█").len(), 1);
        assert_eq!(lines_with(modal, "#305").len(), 1);
        assert!(lines_with(modal, "#212").is_empty());
        assert!(screen.last().unwrap().contains("enter apply  esc clear"));

        app.key(press(KeyCode::Enter));
        let screen = render(&app);

        assert!(lines_with(&screen, "/bob█").is_empty());
        assert_eq!(lines_with(&screen, " /bob").len(), 1);
        assert!(
            screen
                .last()
                .unwrap()
                .contains("c checkout  r review  o open  / filter  ? help  esc close")
        );
    }

    #[test]
    fn the_prs_modal_without_a_match_shows_its_text_and_bar() {
        let mut app = app(Some(board()));
        app.key(press(KeyCode::Char('2')));
        app.key(press(KeyCode::Enter));
        app.key(press(KeyCode::Char('/')));
        for char in "zzz".chars() {
            app.key(press(KeyCode::Char(char)));
        }

        let screen = render(&app);

        assert_eq!(lines_with(&screen, "No matching PRs").len(), 1);
        assert_eq!(lines_with(&screen, "/zzz█").len(), 1);
    }
}
