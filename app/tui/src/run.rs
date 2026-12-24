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

//! The event loop of the TUI, its worker threads and the key actions.

use std::io;
use std::panic;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crossterm::cursor::Show;
use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyboardEnhancementFlags, MouseButton,
    MouseEvent, MouseEventKind, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::execute;
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::backend::CrosstermBackend;
use ratatui::{DefaultTerminal, Terminal};

use crate::actions;
use crate::app::{Action, App, Outcome};
use crate::client::{Api, Client};
use crate::feed::{Feed, Update};
use crate::hidden::{self, Hidden};
use crate::poll;
use crate::refresh::{self, Refresher};
use crate::rex::QuickTerminal;
use crate::runner::SystemRunner;
use crate::stats::{self, StatsRequest};
use crate::ui::{self, Hits};

/// The longest wait for a key before the UI applies worker updates.
const KEY_WAIT: Duration = Duration::from_millis(250);

/// Whether the TUI turned on the kitty keyboard protocol of the terminal.
static ENHANCED_KEYS: AtomicBool = AtomicBool::new(false);

/// Runs the TUI for the GitHub user `user`, using the server at `port`, until the user quits.
/// `hidden_file` keeps the hidden worktrees and repos. `quick_terminal` says what to do with the Rex quick terminal after a switch.
pub fn run(
    port: u16,
    user: String,
    hidden_file: PathBuf,
    quick_terminal: QuickTerminal,
) -> Result<(), String> {
    install_panic_hook();

    let result = open_terminal().and_then(|mut terminal| {
        event_loop(
            &mut terminal,
            Arc::new(Client::new(port)),
            user,
            &hidden_file,
            quick_terminal,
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

/// Enters raw mode and the alternate screen and captures the mouse. Turns on the kitty keyboard protocol when the terminal supports it.
fn enter() -> io::Result<()> {
    terminal::enable_raw_mode()?;
    execute!(io::stdout(), EnterAlternateScreen, EnableMouseCapture)?;

    if terminal::supports_keyboard_enhancement().unwrap_or(false) {
        let flags = KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES;

        execute!(io::stdout(), PushKeyboardEnhancementFlags(flags))?;
        ENHANCED_KEYS.store(true, Ordering::SeqCst);
    }

    Ok(())
}

/// Turns off the kitty keyboard protocol and the mouse capture, leaves raw mode and the alternate screen, and shows the cursor.
fn leave() -> io::Result<()> {
    let keys = if ENHANCED_KEYS.swap(false, Ordering::SeqCst) {
        execute!(io::stdout(), PopKeyboardEnhancementFlags)
    } else {
        Ok(())
    };
    let raw = terminal::disable_raw_mode();
    let screen = execute!(
        io::stdout(),
        DisableMouseCapture,
        LeaveAlternateScreen,
        Show
    );

    keys.and(raw).and(screen)
}

fn failed(error: io::Error) -> String {
    format!("Terminal error: {error}")
}

/// Draws the TUI, applies worker updates and keys, and saves the hidden worktrees and repos in `hidden_file`.
fn event_loop(
    terminal: &mut DefaultTerminal,
    api: Arc<dyn Api>,
    user: String,
    hidden_file: &Path,
    quick_terminal: QuickTerminal,
) -> Result<(), String> {
    let (cache, requests) = mpsc::channel();
    let (sender, updates) = mpsc::channel();
    let (result_sender, results) = mpsc::channel();
    let stats = stats::spawn(Arc::clone(&api), sender.clone());
    let refresher = Refresher::default();
    let mut feed = Feed::default();
    let mut app = new_app(user.clone(), hidden_file);
    let start = Instant::now();

    thread::spawn({
        let api = Arc::clone(&api);
        let stats = stats.clone();

        move || poll::poll(api.as_ref(), &SystemRunner, &requests, &sender, &stats)
    });

    loop {
        let listing = apply(
            &mut app,
            &mut feed,
            &user,
            updates.try_iter(),
            results.try_iter(),
        );

        if let Some(listing) = listing {
            spawn_action(
                listing,
                Arc::clone(&api),
                quick_terminal,
                cache.clone(),
                result_sender.clone(),
            );
        }

        let mut hits = Hits::default();
        let frame = terminal
            .draw(|frame| hits = ui::draw(frame, &app, start.elapsed()))
            .map_err(failed)?;

        app.set_area(frame.area);
        app.set_hits(hits);

        if let Some(action) = next_action(&mut app)? {
            match action {
                Action::Quit => return Ok(()),
                Action::RefreshPrs => {
                    let mut mains = feed.mains();
                    mains.retain(|main| app.reloads(main));

                    start_refresh(
                        &refresher,
                        Arc::clone(&api),
                        mains,
                        stats.clone(),
                        cache.clone(),
                        result_sender.clone(),
                    );
                }
                Action::Lazygit { worktree } => lazygit(terminal, &mut app, &worktree)?,
                Action::SaveHidden(hidden) => save_hidden(&mut app, hidden_file, &hidden),
                Action::ShowRepo { hidden, main } => {
                    save_hidden(&mut app, hidden_file, &hidden);

                    spawn_action(
                        Action::ListPrs { main },
                        Arc::clone(&api),
                        quick_terminal,
                        cache.clone(),
                        result_sender.clone(),
                    );
                }
                action => spawn_action(
                    action,
                    Arc::clone(&api),
                    quick_terminal,
                    cache.clone(),
                    result_sender.clone(),
                ),
            }
        }
    }
}

/// Waits up to `KEY_WAIT` for a key or a left click, applies it to `app` and gives the action it asks for.
fn next_action(app: &mut App) -> Result<Option<Action>, String> {
    if !event::poll(KEY_WAIT).map_err(failed)? {
        return Ok(None);
    }

    let action = match event::read().map_err(failed)? {
        Event::Key(key) => app.key(key),
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            ..
        }) => app.click(column, row, Instant::now()),
        _ => None,
    };

    Ok(action)
}

/// The state of the TUI of `user`, with the hidden worktrees and repos of `hidden_file`. A read failure goes to the footer.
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

/// Applies worker updates and action results, and rebuilds the board when it changes.
/// Gives the first issue listing the app asks for after a new board, if any.
fn apply(
    app: &mut App,
    feed: &mut Feed,
    user: &str,
    updates: impl IntoIterator<Item = Update>,
    results: impl IntoIterator<Item = Result<Outcome, String>>,
) -> Option<Action> {
    let mut changed = false;

    for update in updates {
        changed = true;

        match update {
            Update::Error(error) => app.set_poll_error(error),
            update => feed.apply(update),
        }
    }

    for result in results {
        match result {
            Ok(Outcome::Deleted(worktree)) => {
                feed.forget(&worktree);
                changed = true;
            }
            Ok(outcome) => app.set_outcome(outcome),
            Err(error) => app.set_action_error(error),
        }
    }

    if changed && let Some(board) = feed.board(user) {
        app.set_board(board);

        return app.first_issues_listing();
    }

    None
}

fn start_refresh(
    refresher: &Refresher,
    api: Arc<dyn Api>,
    mains: Vec<String>,
    stats: Sender<StatsRequest>,
    cache: Sender<()>,
    results: Sender<Result<Outcome, String>>,
) -> bool {
    refresher.start(move || {
        let _ = stats.send(StatsRequest::ReadAll);

        if let Some(error) = refresh::refresh(api.as_ref(), &mains) {
            let _ = results.send(Err(error));
        }

        let _ = cache.send(());
    })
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

/// Runs `action` on its own thread and sends its result to `results`, then the end of a checkout.
/// After an action that changes the board, it asks for a cycle.
fn spawn_action(
    action: Action,
    api: Arc<dyn Api>,
    quick_terminal: QuickTerminal,
    cache: Sender<()>,
    results: Sender<Result<Outcome, String>>,
) {
    thread::spawn(move || {
        let result = actions::run(&action, api.as_ref(), &SystemRunner, quick_terminal);

        let changes_board = matches!(
            action,
            Action::Dismiss { .. }
                | Action::ClearAgents { .. }
                | Action::Seen { .. }
                | Action::ListPrs { .. }
                | Action::Delete { .. }
                | Action::ResetBranch(_)
                | Action::Checkout { .. }
                | Action::NewWorktree(_)
        );

        let _ = results.send(result);

        if let Action::Checkout { main, pr, .. } = action {
            let _ = results.send(Ok(Outcome::CheckoutEnded {
                main,
                number: pr.number,
            }));
        }

        if changes_board {
            let _ = cache.send(());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::Page;
    use crate::model::{
        Ci, Issue, Marks, Pr, PrsReply, Repo, RepoGithub, ReposReply, Review, Worktree,
        WorktreeStats,
    };
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use std::sync::Mutex;
    use std::sync::mpsc::{Receiver, SyncSender};

    const USER: &str = "me";
    const WAIT: Duration = Duration::from_secs(5);

    fn repos() -> Update {
        Update::Repos(vec![Repo {
            org: "o".to_string(),
            repo: "r".to_string(),
            path: "/m".to_string(),
            github: "o/r".to_string(),
            name: None,
            error: None,
            worktrees: vec![Worktree {
                path: "/w/a".to_string(),
                branch: Some("a".to_string()),
                head: None,
                parent: None,
            }],
        }])
    }

    #[test]
    fn an_error_update_sets_the_poll_error_and_other_updates_build_the_board() {
        let mut app = App::new(USER.to_string(), Hidden::default());
        let mut feed = Feed::default();
        apply(
            &mut app,
            &mut feed,
            USER,
            [Update::Error(Some("down".to_string()))],
            [],
        );
        assert_eq!(app.board(), None);
        assert_eq!(app.error(), Some("down"));
        apply(&mut app, &mut feed, USER, [repos()], []);
        assert_eq!(app.board().unwrap().worktrees[0].worktree, "/w/a");
        assert_eq!(app.error(), Some("down"));
        apply(&mut app, &mut feed, USER, [Update::Error(None)], []);
        assert_eq!(app.error(), None);
        assert_eq!(app.board().unwrap().worktrees.len(), 1);
    }

    #[test]
    fn a_deleted_outcome_removes_the_row_at_once() {
        let mut app = App::new(USER.to_string(), Hidden::default());
        let mut feed = Feed::default();
        apply(&mut app, &mut feed, USER, [repos()], []);
        apply(
            &mut app,
            &mut feed,
            USER,
            [],
            [Ok(Outcome::Deleted("/w/a".to_string()))],
        );
        assert!(app.board().unwrap().worktrees.is_empty());
        apply(
            &mut app,
            &mut feed,
            USER,
            [
                repos(),
                Update::Stats(WorktreeStats {
                    path: "/w/a".to_string(),
                    ..WorktreeStats::default()
                }),
            ],
            [],
        );
        assert!(app.board().unwrap().worktrees.is_empty());
    }

    #[test]
    fn an_action_error_survives_a_later_good_update() {
        let mut app = App::default();
        let mut feed = Feed::default();
        apply(
            &mut app,
            &mut feed,
            USER,
            [],
            [Err("Cannot run zed".to_string())],
        );
        apply(
            &mut app,
            &mut feed,
            USER,
            [repos(), Update::Error(None)],
            [],
        );
        assert_eq!(app.error(), Some("Cannot run zed"));
    }

    #[test]
    fn a_board_after_the_issues_tab_opens_starts_its_first_listing_once() {
        let mut app = App::new(USER.to_string(), Hidden::default());
        let mut feed = Feed::default();
        app.key(KeyEvent::new(KeyCode::Char('3'), KeyModifiers::NONE));
        app.key(KeyEvent::new(KeyCode::Char(']'), KeyModifiers::NONE));

        assert_eq!(
            apply(&mut app, &mut feed, USER, [repos()], []),
            Some(Action::ListIssues {
                main: "/m".to_string(),
            })
        );
        assert_eq!(apply(&mut app, &mut feed, USER, [repos()], []), None);

        let mut prs = App::new(USER.to_string(), Hidden::default());

        assert_eq!(
            apply(&mut prs, &mut Feed::default(), USER, [repos()], []),
            None
        );
    }

    #[test]
    fn action_outcomes_still_reach_the_app() {
        let mut app = App::default();
        apply(
            &mut app,
            &mut Feed::default(),
            USER,
            [],
            [Ok(Outcome::Notice("Done".to_string()))],
        );
        assert_eq!(app.notice(), Some("Done"));
    }

    struct RefreshApi {
        calls: Mutex<Vec<String>>,
        started: SyncSender<()>,
        release: Mutex<Receiver<()>>,
    }

    impl Api for RefreshApi {
        fn prs(&self, main: &str, cached: bool) -> Result<PrsReply, String> {
            assert!(!cached);
            self.calls.lock().unwrap().push(format!("list {main}"));
            self.started.send(()).unwrap();
            self.release.lock().unwrap().recv().unwrap();
            Ok(PrsReply {
                prs: None,
                error: Some("not logged in".to_string()),
            })
        }
        fn github(&self, main: &str, cached: bool) -> Result<Option<RepoGithub>, String> {
            assert!(!cached);
            self.calls.lock().unwrap().push(format!("fetch {main}"));
            Ok(None)
        }
        fn repos(&self) -> Result<ReposReply, String> {
            unreachable!()
        }
        fn marks(&self) -> Result<Marks, String> {
            unreachable!()
        }
        fn worktree_stats(&self, _: &str) -> Result<WorktreeStats, String> {
            unreachable!()
        }
        fn checkout(&self, main: &str, number: u64) -> Result<String, String> {
            Err(format!("cannot check out {number} of {main}"))
        }
        fn issues(&self, _: &str) -> Result<Vec<Issue>, String> {
            unreachable!()
        }
        fn add_worktree(
            &self,
            _: &str,
            _: &str,
            _: Option<u64>,
            _: Option<&str>,
        ) -> Result<String, String> {
            unreachable!()
        }
        fn open(&self, _: &str, _: &str) -> Result<(), String> {
            unreachable!()
        }
        fn dismiss(&self, _: &str, _: u64) -> Result<(), String> {
            unreachable!()
        }
        fn seen(&self, _: &str) -> Result<(), String> {
            unreachable!()
        }
        fn remove(&self, _: &str, _: bool) -> Result<(), String> {
            unreachable!()
        }
        fn page_url(&self, _: &Page) -> String {
            unreachable!()
        }
    }

    #[test]
    fn a_failed_checkout_sends_its_error_then_its_end() {
        let (started, _running) = mpsc::sync_channel(0);
        let (_release, blocker) = mpsc::channel();
        let api = Arc::new(RefreshApi {
            calls: Mutex::new(Vec::new()),
            started,
            release: Mutex::new(blocker),
        });
        let (cache, cycles) = mpsc::channel();
        let (sender, results) = mpsc::channel();
        let action = Action::Checkout {
            main: "/m".to_string(),
            org: "o".to_string(),
            repo: "r".to_string(),
            pr: Box::new(Pr {
                number: 7,
                title: "Feat".to_string(),
                author: "alice".to_string(),
                branch: "alice/feat".to_string(),
                draft: false,
                ci: Ci::None,
                review: Review::None,
                additions: 0,
                deletions: 0,
                review_requested: false,
            }),
            review: false,
        };

        spawn_action(action, api, QuickTerminal::Reopen, cache, sender);

        assert_eq!(
            results.recv_timeout(WAIT).unwrap(),
            Err("cannot check out 7 of /m".to_string())
        );
        assert_eq!(
            results.recv_timeout(WAIT).unwrap(),
            Ok(Outcome::CheckoutEnded {
                main: "/m".to_string(),
                number: 7,
            })
        );
        cycles.recv_timeout(WAIT).unwrap();
    }

    #[test]
    fn refresh_requests_stats_once_and_a_cache_cycle_after_finishing() {
        let (started, running) = mpsc::sync_channel(0);
        let (release, blocker) = mpsc::channel();
        let api = Arc::new(RefreshApi {
            calls: Mutex::new(Vec::new()),
            started,
            release: Mutex::new(blocker),
        });
        let refresher = Refresher::default();
        let (stats, stats_requests) = mpsc::channel();
        let (cache, cycles) = mpsc::channel();
        let (sender, results) = mpsc::channel();
        assert!(start_refresh(
            &refresher,
            api.clone(),
            vec!["/m".to_string()],
            stats.clone(),
            cache.clone(),
            sender.clone()
        ));
        running.recv_timeout(WAIT).unwrap();
        assert!(matches!(
            stats_requests.recv_timeout(WAIT).unwrap(),
            StatsRequest::ReadAll
        ));
        assert!(cycles.try_recv().is_err());
        assert!(!start_refresh(
            &refresher,
            api.clone(),
            vec!["/m".to_string()],
            stats,
            cache,
            sender
        ));
        assert!(stats_requests.try_recv().is_err());
        release.send(()).unwrap();
        assert_eq!(
            results.recv_timeout(WAIT).unwrap(),
            Err("/m: not logged in".to_string())
        );
        cycles.recv_timeout(WAIT).unwrap();
        assert_eq!(*api.calls.lock().unwrap(), ["list /m", "fetch /m"]);
        assert!(cycles.try_recv().is_err());
    }
}
