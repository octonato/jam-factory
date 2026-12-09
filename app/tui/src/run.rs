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

//! The event loop of the TUI: the terminal, the poll thread and the key actions.

use std::io;
use std::panic;
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crossterm::cursor::Show;
use crossterm::event::{self, Event};
use crossterm::execute;
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::backend::CrosstermBackend;
use ratatui::{DefaultTerminal, Terminal};

use crate::actions;
use crate::app::{Action, App};
use crate::client::{Api, Client};
use crate::poll::{POLL_EVERY, Poller, Snapshot};
use crate::runner::SystemRunner;
use crate::ui;

/// The longest wait for a key before the UI applies new snapshots.
const KEY_WAIT: Duration = Duration::from_millis(250);

/// A request to the poll thread for a cycle now.
struct Refresh {
    /// Whether the cycle lists the PRs with `gh`.
    force_prs: bool,
}

/// Runs the TUI for the GitHub user `user`, using the server at `port`, until the user quits.
pub fn run(port: u16, user: String) -> Result<(), String> {
    install_panic_hook();

    let result = open_terminal()
        .and_then(|mut terminal| event_loop(&mut terminal, Arc::new(Client::new(port)), user));

    let restored = leave().map_err(failed);

    result.and(restored)
}

/// Makes a panic restore the terminal before the previous panic hook runs.
fn install_panic_hook() {
    let previous = panic::take_hook();

    panic::set_hook(Box::new(move |info| {
        let _ = leave();
        previous(info);
    }));
}

/// Enters raw mode and the alternate screen, then returns the terminal.
fn open_terminal() -> Result<DefaultTerminal, String> {
    enter().map_err(failed)?;

    Terminal::new(CrosstermBackend::new(io::stdout())).map_err(failed)
}

/// Enters raw mode and the alternate screen.
fn enter() -> io::Result<()> {
    terminal::enable_raw_mode()?;
    execute!(io::stdout(), EnterAlternateScreen)
}

/// Leaves raw mode and the alternate screen, and shows the cursor.
fn leave() -> io::Result<()> {
    let raw = terminal::disable_raw_mode();
    let screen = execute!(io::stdout(), LeaveAlternateScreen, Show);

    raw.and(screen)
}

fn failed(error: io::Error) -> String {
    format!("Terminal error: {error}")
}

/// Draws the TUI, applies keys, snapshots and action failures, and runs the actions until `Quit`.
fn event_loop(
    terminal: &mut DefaultTerminal,
    api: Arc<dyn Api>,
    user: String,
) -> Result<(), String> {
    let (refresh, refreshes) = mpsc::channel();
    let (snapshot_sender, snapshots) = mpsc::channel();
    let (error_sender, errors) = mpsc::channel();

    thread::spawn({
        let api = Arc::clone(&api);
        let user = user.clone();

        move || poll(api.as_ref(), user, &refreshes, &snapshot_sender)
    });

    let mut app = App::new(user);

    loop {
        terminal
            .draw(|frame| ui::draw(frame, &app))
            .map_err(failed)?;

        if event::poll(KEY_WAIT).map_err(failed)?
            && let Event::Key(key) = event::read().map_err(failed)?
            && let Some(action) = app.key(key)
        {
            match action {
                Action::Quit => return Ok(()),
                Action::RefreshPrs => request(&refresh, true),
                Action::Lazygit { worktree } => lazygit(terminal, &mut app, &worktree)?,
                action => spawn_action(
                    action,
                    Arc::clone(&api),
                    refresh.clone(),
                    error_sender.clone(),
                ),
            }
        }

        for snapshot in snapshots.try_iter() {
            apply(&mut app, snapshot);
        }

        for error in errors.try_iter() {
            app.set_action_error(error);
        }
    }
}

/// Sends a snapshot to `snapshots` every `POLL_EVERY`, or at once on a request from `refreshes`.
fn poll(api: &dyn Api, user: String, refreshes: &Receiver<Refresh>, snapshots: &Sender<Snapshot>) {
    let mut poller = Poller::new(user);
    let mut force_prs = false;

    loop {
        let snapshot = poller.cycle(api, Instant::now(), force_prs);

        if snapshots.send(snapshot).is_err() {
            return;
        }

        force_prs = match refreshes.recv_timeout(POLL_EVERY) {
            Ok(first) => refreshes
                .try_iter()
                .fold(first.force_prs, |force, next| force || next.force_prs),
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => return,
        };
    }
}

/// Asks the poll thread for a cycle now.
fn request(refresh: &Sender<Refresh>, force_prs: bool) {
    let _ = refresh.send(Refresh { force_prs });
}

/// Shows the board of `snapshot`, when it has one, and its error.
fn apply(app: &mut App, snapshot: Snapshot) {
    if let Some(board) = snapshot.board {
        app.set_board(board);
    }

    app.set_poll_error(snapshot.error);
}

/// Suspends the TUI to run lazygit in `worktree`. A launch failure goes to the footer.
fn lazygit(terminal: &mut DefaultTerminal, app: &mut App, worktree: &str) -> Result<(), String> {
    leave().map_err(failed)?;

    let launched = Command::new("lazygit").current_dir(worktree).status();

    enter().map_err(failed)?;
    terminal.clear().map_err(failed)?;

    if let Err(error) = launched {
        app.set_action_error(format!("Cannot run lazygit: {error}"));
    }

    Ok(())
}

/// Runs `action` on its own thread. It sends a failure to `errors`. After a dismiss, it asks for a cycle.
fn spawn_action(
    action: Action,
    api: Arc<dyn Api>,
    refresh: Sender<Refresh>,
    errors: Sender<String>,
) {
    thread::spawn(move || {
        let result = actions::run(&action, api.as_ref(), &SystemRunner);

        match result {
            Ok(()) if matches!(action, Action::Dismiss { .. }) => request(&refresh, false),
            Ok(()) => {}
            Err(error) => {
                let _ = errors.send(error);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Board;

    #[test]
    fn a_snapshot_without_a_board_keeps_the_board_loading() {
        let mut app = App::new("me".to_string());

        apply(
            &mut app,
            Snapshot {
                board: None,
                error: Some("down".to_string()),
            },
        );

        assert_eq!(app.board(), None);
        assert_eq!(app.error(), Some("down"));

        apply(
            &mut app,
            Snapshot {
                board: Some(Board::default()),
                error: None,
            },
        );

        assert_eq!(app.board(), Some(&Board::default()));
        assert_eq!(app.error(), None);
    }

    #[test]
    fn each_snapshot_replaces_the_poll_error() {
        let mut app = App::new("me".to_string());

        for error in [Some("down"), Some("boom"), None] {
            apply(
                &mut app,
                Snapshot {
                    board: Some(Board::default()),
                    error: error.map(str::to_string),
                },
            );

            assert_eq!(app.error(), error);
        }
    }

    #[test]
    fn an_action_error_survives_a_later_good_snapshot() {
        let mut app = App::new("me".to_string());
        app.set_action_error("Cannot run zed".to_string());

        apply(
            &mut app,
            Snapshot {
                board: Some(Board::default()),
                error: None,
            },
        );

        assert_eq!(app.error(), Some("Cannot run zed"));
    }
}
