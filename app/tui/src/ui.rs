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

//! The drawing of the TUI: both panes, the footer and the quit dialog.

use jam_board_core::version::BUILD_VERSION;
use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Padding, Paragraph, Row as TableRow, Table, TableState};

use crate::app::{App, Pane};
use crate::board::Row;
use crate::model::{Ci, Pr, Review};

/// The keys the footer lists, with their labels.
const KEYS: [(&str, &str); 8] = [
    ("z", "zed"),
    ("i", "intellij"),
    ("g", "lazygit"),
    ("t", "rex"),
    ("j", "board"),
    ("esc", "dismiss"),
    ("r", "refresh"),
    ("q", "quit"),
];

/// The text of the quit dialog.
const QUIT: &str = " Quit jam-board-tui?  Confirm (q), Cancel (n/Esc) ";

/// The color of the action mark.
const ORANGE: Color = Color::Rgb(255, 165, 0);

/// The index of the title column in the rows of both panes.
const TITLE_COLUMN: usize = 4;

/// Draws `app` on `frame`.
pub fn draw(frame: &mut Frame, app: &App) {
    let [mine, reviews, footer] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    draw_pane(frame, app, Pane::Mine, mine);
    draw_pane(frame, app, Pane::Reviews, reviews);
    draw_footer(frame, app, footer);

    if app.confirming_quit() {
        draw_quit_dialog(frame);
    }
}

/// Draws `pane` in `area`: its rows, or its loading or empty text.
fn draw_pane(frame: &mut Frame, app: &App, pane: Pane, area: Rect) {
    let focused = app.focus() == pane;

    let block = Block::bordered()
        .title(Span::styled(
            format!(" {} ", title(pane)),
            title_style(focused),
        ))
        .border_style(border_style(focused))
        .padding(Padding::horizontal(1));

    let Some(board) = app.board() else {
        draw_text(frame, block, "Loading…", area);
        return;
    };

    let (rows, empty) = match pane {
        Pane::Mine => (&board.mine, "No worktrees"),
        Pane::Reviews => (&board.reviews, "No PRs under review"),
    };

    if rows.is_empty() {
        draw_text(frame, block, empty, area);
        return;
    }

    let cells: Vec<Vec<Span>> = rows
        .iter()
        .map(|row| match pane {
            Pane::Mine => mine_cells(row),
            Pane::Reviews => review_cells(row),
        })
        .collect();
    let widths = widths(&cells);

    let table = Table::new(cells.into_iter().map(TableRow::new), widths)
        .block(block)
        .column_spacing(2)
        .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED | Modifier::BOLD));

    let selected = app.selected(pane).filter(|_| focused);
    let mut state = TableState::default().with_selected(selected);

    frame.render_stateful_widget(table, area, &mut state);
}

/// Draws `block` in `area`, with the dimmed `text` inside.
fn draw_text(frame: &mut Frame, block: Block, text: &str, area: Rect) {
    let text = Span::styled(text, Style::new().fg(Color::DarkGray));

    frame.render_widget(Paragraph::new(text).block(block), area);
}

fn title(pane: Pane) -> &'static str {
    match pane {
        Pane::Mine => "1 My work",
        Pane::Reviews => "2 Reviews",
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

/// The cells of a My work row.
fn mine_cells(row: &Row) -> Vec<Span<'static>> {
    let mut cells = vec![mark(row), repo(row), branch(row)];

    if let Some(pr) = &row.pr {
        cells.extend([number(pr), pr_title(pr), draft(pr), ci(pr), review(pr)]);
    }

    cells
}

/// The cells of a Reviews row.
fn review_cells(row: &Row) -> Vec<Span<'static>> {
    let mut cells = vec![mark(row), repo(row)];

    if let Some(pr) = &row.pr {
        cells.extend([number(pr), author(pr), pr_title(pr), ci(pr)]);
    }

    cells
}

/// The column widths of `cells`: each fits its widest cell, and the title column fills the rest.
fn widths(cells: &[Vec<Span>]) -> Vec<Constraint> {
    let columns = cells.iter().map(Vec::len).max().unwrap_or(0);

    (0..columns)
        .map(|column| {
            if column == TITLE_COLUMN {
                return Constraint::Fill(1);
            }

            let widest = cells
                .iter()
                .filter_map(|row| row.get(column))
                .map(Span::width)
                .max()
                .unwrap_or(0);

            Constraint::Length(length(widest))
        })
        .collect()
}

/// The action mark of `row`: an orange dot, or a blank.
fn mark(row: &Row) -> Span<'static> {
    if row.marked {
        Span::styled("●", Style::new().fg(ORANGE))
    } else {
        Span::raw(" ")
    }
}

fn repo(row: &Row) -> Span<'static> {
    Span::raw(format!("{}/{}", row.org, row.repo))
}

/// The branch of `row`, or its short sha when HEAD is detached.
fn branch(row: &Row) -> Span<'static> {
    Span::styled(row.branch.clone(), Style::new().fg(Color::Cyan))
}

fn number(pr: &Pr) -> Span<'static> {
    Span::styled(format!("#{}", pr.number), Style::new().fg(Color::Magenta))
}

fn author(pr: &Pr) -> Span<'static> {
    Span::styled(pr.author.clone(), Style::new().fg(Color::LightBlue))
}

fn pr_title(pr: &Pr) -> Span<'static> {
    Span::raw(pr.title.clone())
}

/// The draft tag of `pr`, or a blank.
fn draft(pr: &Pr) -> Span<'static> {
    if pr.draft {
        Span::styled("draft", Style::new().fg(Color::DarkGray))
    } else {
        Span::raw("")
    }
}

/// The CI glyph of `pr`.
fn ci(pr: &Pr) -> Span<'static> {
    match pr.ci {
        Ci::None => Span::raw(""),
        Ci::Passing => Span::styled("✓", Style::new().fg(Color::Green)),
        Ci::Pending => Span::styled("…", Style::new().fg(Color::Yellow)),
        Ci::Failing => Span::styled("✗", Style::new().fg(Color::Red)),
    }
}

/// The review state of `pr`.
fn review(pr: &Pr) -> Span<'static> {
    match pr.review {
        Review::None => Span::raw(""),
        Review::Commented => Span::raw("commented"),
        Review::ReviewRequired => Span::styled("review required", Style::new().fg(Color::Yellow)),
        Review::Approved => Span::styled("approved", Style::new().fg(Color::Green)),
        Review::ChangesRequested => Span::styled("changes", Style::new().fg(Color::Red)),
    }
}

/// Draws the footer in `area`: the key list or the error, with the version at the right end.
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

    let line = match app.error() {
        Some(error) => Line::styled(format!(" {error}"), Style::new().fg(Color::Red)),
        None => keys(),
    };

    frame.render_widget(Paragraph::new(line), left);
    frame.render_widget(Paragraph::new(version), right);
}

/// The key list of the footer, with each key highlighted.
fn keys() -> Line<'static> {
    let mut spans = vec![Span::raw(" ")];

    for (index, (key, label)) in KEYS.into_iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }

        spans.push(Span::styled(key, Style::new().fg(Color::Magenta)));
        spans.push(Span::raw(format!(" {label}")));
    }

    Line::from(spans)
}

/// Draws the quit dialog in the center of the frame.
fn draw_quit_dialog(frame: &mut Frame) {
    let text = Span::styled(
        QUIT,
        Style::new().fg(Color::White).add_modifier(Modifier::BOLD),
    );

    let [area] = Layout::horizontal([Constraint::Length(length(text.width()) + 2)])
        .flex(Flex::Center)
        .areas(frame.area());
    let [area] = Layout::vertical([Constraint::Length(3)])
        .flex(Flex::Center)
        .areas(area);

    let block = Block::bordered()
        .border_style(Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD))
        .style(Style::new().bg(Color::Black));

    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(text).block(block), area);
}

fn length(width: usize) -> u16 {
    u16::try_from(width).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::board::Board;

    const KEY_LIST: &str =
        "z zed  i intellij  g lazygit  t rex  j board  esc dismiss  r refresh  q quit";

    const QUIT_TEXT: &str = " Quit jam-board-tui?  Confirm (q), Cancel (n/Esc) ";

    /// The lines of the 100×20 screen that shows `app`.
    fn render(app: &App) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(100, 20)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();

        let buffer = terminal.backend().buffer();
        let width = usize::from(buffer.area.width);

        buffer
            .content
            .chunks(width)
            .map(|line| line.iter().map(|cell| cell.symbol()).collect())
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

    /// The column of the first `text` in `line`, counted in characters.
    fn column(line: &str, text: &str) -> Option<usize> {
        line.find(text).map(|byte| line[..byte].chars().count())
    }

    fn app(board: Option<Board>) -> App {
        let mut app = App::new("octonato".to_string());

        if let Some(board) = board {
            app.set_board(board);
        }

        app
    }

    fn board() -> Board {
        Board {
            mine: vec![
                Row {
                    worktree: "/w/jb-tui".to_string(),
                    org: "octonato".to_string(),
                    repo: "jam-factory".to_string(),
                    branch: "jb-tui".to_string(),
                    pr: Some(Pr {
                        number: 212,
                        title: "Jam Board TUI".to_string(),
                        author: "octonato".to_string(),
                        branch: "jb-tui".to_string(),
                        draft: true,
                        ci: Ci::Passing,
                        review: Review::ChangesRequested,
                    }),
                    marked: true,
                },
                Row {
                    worktree: "/w/fix-footer".to_string(),
                    org: "octonato".to_string(),
                    repo: "jam-factory".to_string(),
                    branch: "fix-footer".to_string(),
                    pr: None,
                    marked: false,
                },
            ],
            reviews: vec![Row {
                worktree: "/w/rate-limit".to_string(),
                org: "akka".to_string(),
                repo: "sdk".to_string(),
                branch: "alice/rate-limit".to_string(),
                pr: Some(Pr {
                    number: 4120,
                    title: "Rate limit the gateway".to_string(),
                    author: "alice".to_string(),
                    branch: "alice/rate-limit".to_string(),
                    draft: false,
                    ci: Ci::Failing,
                    review: Review::None,
                }),
                marked: false,
            }],
        }
    }

    #[test]
    fn loading_shows_in_both_panes() {
        let screen = render(&app(None));

        assert_eq!(lines_with(&screen, "1 My work").len(), 1);
        assert_eq!(lines_with(&screen, "2 Reviews").len(), 1);
        assert_eq!(lines_with(&screen, "Loading…").len(), 2);
    }

    #[test]
    fn rows_show_mark_repo_branch_and_pr() {
        let screen = render(&app(Some(board())));

        let mine = lines_with(&screen, "jb-tui");
        assert_eq!(mine.len(), 1);
        for text in [
            "●",
            "octonato/jam-factory",
            "#212",
            "Jam Board TUI",
            "draft",
            "✓",
            "changes",
        ] {
            assert!(mine[0].contains(text), "{text} in {}", mine[0]);
        }

        let without_pr = lines_with(&screen, "fix-footer");
        assert_eq!(without_pr.len(), 1);
        assert!(without_pr[0].contains("octonato/jam-factory"));
        assert!(!without_pr[0].contains("●"));

        let review = lines_with(&screen, "akka/sdk");
        assert_eq!(review.len(), 1);
        for text in ["#4120", "alice", "Rate limit the gateway", "✗"] {
            assert!(review[0].contains(text), "{text} in {}", review[0]);
        }
        assert!(!review[0].contains("●"));
    }

    #[test]
    fn columns_align_across_rows() {
        let screen = render(&app(Some(board())));

        let marked = lines_with(&screen, "jb-tui")[0];
        let unmarked = lines_with(&screen, "fix-footer")[0];

        assert_eq!(column(marked, "octonato"), column(unmarked, "octonato"));
        assert_eq!(column(marked, "jb-tui"), column(unmarked, "fix-footer"));
    }

    #[test]
    fn empty_panes_show_their_texts() {
        let screen = render(&app(Some(Board::default())));

        assert_eq!(lines_with(&screen, "No worktrees").len(), 1);
        assert_eq!(lines_with(&screen, "No PRs under review").len(), 1);
        assert!(lines_with(&screen, "Loading…").is_empty());
    }

    #[test]
    fn the_footer_shows_the_keys_and_the_version() {
        let screen = render(&app(Some(board())));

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

    #[test]
    fn the_quit_dialog_shows_its_text() {
        let mut app = app(Some(board()));

        assert!(lines_with(&render(&app), QUIT_TEXT).is_empty());

        app.key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE));

        assert_eq!(lines_with(&render(&app), QUIT_TEXT).len(), 1);
    }
}
