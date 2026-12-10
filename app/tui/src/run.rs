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
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crossterm::cursor::Show;
use crossterm::event::{
    self, Event, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags,
    PushKeyboardEnhancementFlags,
};
use crossterm::execute;
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::backend::CrosstermBackend;
use ratatui::{DefaultTerminal, Terminal};

use crate::actions;
use crate::app::{Action, App, Outcome};
use crate::client::{Api, Client};
use crate::hidden::{self, Hidden};
use crate::poll::{POLL_EVERY, Poller, Snapshot};
use crate::runner::SystemRunner;
use crate::ui;

/// The longest wait for a key before the UI applies new snapshots.
const KEY_WAIT: Duration = Duration::from_millis(250);

/// Whether the TUI turned on the kitty keyboard protocol of the terminal.
static ENHANCED_KEYS: AtomicBool = AtomicBool::new(false);

/// A request to the poll thread for a cycle now.
struct Refresh {
    /// Whether the cycle lists the PRs with `gh` and reads the worktree stats.
    force: bool,
}

/// Runs the TUI for the GitHub user `user`, using the server at `port`, until the user quits.
/// `hidden_file` keeps the hidden worktrees.
pub fn run(port: u16, user: String, hidden_file: PathBuf) -> Result<(), String> {
    install_panic_hook();

    let result = open_terminal().and_then(|mut terminal| {
        event_loop(
            &mut terminal,
            Arc::new(Client::new(port)),
            user,
            &hidden_file,
        )
    });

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

/// Enters raw mode and the alternate screen. Turns on the kitty keyboard protocol when the terminal supports it.
fn enter() -> io::Result<()> {
    terminal::enable_raw_mode()?;
    execute!(io::stdout(), EnterAlternateScreen)?;

    if terminal::supports_keyboard_enhancement().unwrap_or(false) {
        let flags = KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES;

        execute!(io::stdout(), PushKeyboardEnhancementFlags(flags))?;
        ENHANCED_KEYS.store(true, Ordering::SeqCst);
    }

    Ok(())
}

/// Turns off the kitty keyboard protocol, leaves raw mode and the alternate screen, and shows the cursor.
fn leave() -> io::Result<()> {
    let keys = if ENHANCED_KEYS.swap(false, Ordering::SeqCst) {
        execute!(io::stdout(), PopKeyboardEnhancementFlags)
    } else {
        Ok(())
    };
    let raw = terminal::disable_raw_mode();
    let screen = execute!(io::stdout(), LeaveAlternateScreen, Show);

    keys.and(raw).and(screen)
}

fn failed(error: io::Error) -> String {
    format!("Terminal error: {error}")
}

/// Draws the TUI, applies keys, snapshots and action results, and runs the actions until `Quit`.
/// The hidden worktrees come from and go to `hidden_file`.
fn event_loop(
    terminal: &mut DefaultTerminal,
    api: Arc<dyn Api>,
    user: String,
    hidden_file: &Path,
) -> Result<(), String> {
    let (refresh, refreshes) = mpsc::channel();
    let (snapshot_sender, snapshots) = mpsc::channel();
    let (result_sender, results) = mpsc::channel();

    let mut app = new_app(user.clone(), hidden_file);

    thread::spawn({
        let api = Arc::clone(&api);

        move || poll(api.as_ref(), user, &refreshes, &snapshot_sender)
    });

    loop {
        let frame = terminal
            .draw(|frame| ui::draw(frame, &app))
            .map_err(failed)?;

        app.set_height(frame.area.height);

        if event::poll(KEY_WAIT).map_err(failed)?
            && let Event::Key(key) = event::read().map_err(failed)?
            && let Some(action) = app.key(key)
        {
            match action {
                Action::Quit => return Ok(()),
                Action::RefreshPrs => request(&refresh, true),
                Action::Lazygit { worktree } => lazygit(terminal, &mut app, &worktree)?,
                Action::SaveHidden(hidden) => save_hidden(&mut app, hidden_file, &hidden),
                action => spawn_action(
                    action,
                    Arc::clone(&api),
                    refresh.clone(),
                    result_sender.clone(),
                ),
            }
        }

        for snapshot in snapshots.try_iter() {
            apply(&mut app, snapshot);
        }

        for result in results.try_iter() {
            match result {
                Ok(outcome) => app.set_outcome(outcome),
                Err(error) => app.set_action_error(error),
            }
        }
    }
}

/// The state of the TUI of `user`, with the hidden worktrees of `hidden_file`. A read failure goes to the footer.
fn new_app(user: String, hidden_file: &Path) -> App {
    match hidden::load(hidden_file) {
        Ok(hidden) => App::new(user, hidden),
        Err(error) => {
            let mut app = App::new(user, Hidden::default());
            app.set_action_error(error);

            app
        }
    }
}

/// Writes `hidden` to `hidden_file`. A write failure goes to the footer.
fn save_hidden(app: &mut App, hidden_file: &Path, hidden: &Hidden) {
    if let Err(error) = hidden::save(hidden_file, hidden) {
        app.set_action_error(error);
    }
}

/// Sends a snapshot to `snapshots` every `POLL_EVERY`, or at once on a request from `refreshes`.
fn poll(api: &dyn Api, user: String, refreshes: &Receiver<Refresh>, snapshots: &Sender<Snapshot>) {
    let mut poller = Poller::new(user);
    let mut force = false;

    loop {
        let snapshot = poller.cycle(api, &SystemRunner, Instant::now(), force);

        if snapshots.send(snapshot).is_err() {
            return;
        }

        force = match refreshes.recv_timeout(POLL_EVERY) {
            Ok(first) => refreshes
                .try_iter()
                .fold(first.force, |force, next| force || next.force),
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => return,
        };
    }
}

/// Asks the poll thread for a cycle now.
fn request(refresh: &Sender<Refresh>, force: bool) {
    let _ = refresh.send(Refresh { force });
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

/// Runs `action` on its own thread and sends its result to `results`. After an action that changes the board, it asks for a cycle.
fn spawn_action(
    action: Action,
    api: Arc<dyn Api>,
    refresh: Sender<Refresh>,
    results: Sender<Result<Outcome, String>>,
) {
    thread::spawn(move || {
        let result = actions::run(&action, api.as_ref(), &SystemRunner);

        let changes_board = matches!(
            action,
            Action::Dismiss { .. }
                | Action::Delete { .. }
                | Action::ResetBranch(_)
                | Action::Checkout { .. }
                | Action::NewWorktree(_)
        );

        if result.is_ok() && changes_board {
            request(&refresh, false);
        }

        let _ = results.send(result);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Board;

    #[test]
    fn a_snapshot_without_a_board_keeps_the_board_loading() {
        let mut app = App::default();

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
        let mut app = App::default();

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
        let mut app = App::default();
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
