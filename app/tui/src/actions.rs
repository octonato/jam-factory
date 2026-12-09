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

//! Runs the key actions that call the server, Rex, git or Jam Board Desktop.

use std::path::Path;

use jam_board_core::link::open_link;

use crate::app::{Action, Outcome};
use crate::board::Row;
use crate::branch::{self, Check};
use crate::client::Api;
use crate::rex;
use crate::runner::Runner;

/// The command a review tab runs.
const REVIEW: [&str; 2] = ["claude", "/jam:review"];

/// Runs `action` with `api` and `runner`. Does nothing for `Lazygit`, `RefreshPrs` and `Quit`.
pub fn run(action: &Action, api: &dyn Api, runner: &dyn Runner) -> Result<Outcome, String> {
    match action {
        Action::Open { tool, worktree } => api.open(tool, worktree).map(done),
        Action::Dismiss { worktree, number } => api.dismiss(worktree, *number).map(done),
        Action::Delete { worktree, force } => api.remove(worktree, *force).map(done),
        Action::Board { worktree } => open_board(runner, worktree).map(done),
        Action::Rex { author, row } => {
            let (label, window) = session(author, row);

            rex::open_session(runner, &label, window, &row.worktree).map(done)
        }
        Action::Review { author, row } => {
            let (label, window) = session(author, row);

            rex::run_in_session(runner, &label, window, &row.worktree, "review", &REVIEW).map(done)
        }
        Action::CheckBranch { worktree, branch } => {
            let outcome = match branch::check(runner, worktree, branch)? {
                Check::UpToDate { upstream } => {
                    Outcome::Notice(format!("Already up to date with {upstream}"))
                }
                Check::Behind(reset) => Outcome::ConfirmReset(reset),
            };

            Ok(outcome)
        }
        Action::ResetBranch(reset) => {
            branch::reset(runner, reset)?;

            Ok(Outcome::Notice(format!(
                "Reset {} to {} ({} -> {})",
                reset.branch, reset.upstream, reset.from, reset.to
            )))
        }
        Action::Lazygit { .. } | Action::RefreshPrs | Action::Quit => Ok(Outcome::Done),
    }
}

fn done(_: ()) -> Outcome {
    Outcome::Done
}

/// The label of the Rex session of `row` by `author`, and the label of its first window.
fn session<'a>(author: &str, row: &'a Row) -> (String, &'a str) {
    let label = rex::label(author, &row.org, &row.repo, &row.branch);

    (label, rex::last_segment(&row.branch))
}

/// Opens `worktree` in Jam Board Desktop with the macOS `open` command.
fn open_board(runner: &dyn Runner, worktree: &str) -> Result<(), String> {
    let url = open_link(Path::new(worktree))?;

    runner
        .run("open", &[url.to_string()])
        .map(|_| ())
        .map_err(|error| format!("open {url} failed: {error}"))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::branch::Reset;
    use crate::model::{Marks, PrsReply, ReposReply, StatsReply};

    /// A runner that records its calls. It returns the stdout of the first reply whose key matches an arg.
    #[derive(Default)]
    struct StubRunner {
        replies: Vec<(&'static str, &'static str)>,
        calls: Mutex<Vec<(String, Vec<String>)>>,
    }

    impl Runner for StubRunner {
        fn run(&self, program: &str, args: &[String]) -> Result<String, String> {
            self.calls
                .lock()
                .unwrap()
                .push((program.to_string(), args.to_vec()));

            let reply = self
                .replies
                .iter()
                .find(|(key, _)| args.iter().any(|arg| arg == key))
                .map_or("", |(_, reply)| reply);

            Ok(reply.to_string())
        }
    }

    /// An `Api` that records the open and dismiss calls.
    #[derive(Default)]
    struct StubApi {
        calls: Mutex<Vec<String>>,
    }

    impl Api for StubApi {
        fn repos(&self) -> Result<ReposReply, String> {
            unreachable!("actions never read the repos")
        }

        fn prs(&self, _main: &str, _cached: bool) -> Result<PrsReply, String> {
            unreachable!("actions never read the PRs")
        }

        fn marks(&self) -> Result<Marks, String> {
            unreachable!("actions never read the marks")
        }

        fn stats(&self, _main: &str) -> Result<StatsReply, String> {
            unreachable!("actions never read the stats")
        }

        fn open(&self, tool: &str, worktree: &str) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("open {tool} {worktree}"));
            Ok(())
        }

        fn dismiss(&self, worktree: &str, number: u64) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("dismiss {worktree} {number}"));
            Ok(())
        }

        fn remove(&self, worktree: &str, force: bool) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("remove {worktree} {force}"));
            Ok(())
        }
    }

    /// The row of `/w/feat` on `alice/feat` of `o/r`.
    fn feat() -> Box<Row> {
        Box::new(Row {
            worktree: "/w/feat".to_string(),
            org: "o".to_string(),
            repo: "r".to_string(),
            branch: "alice/feat".to_string(),
            pr: None,
            author: "alice".to_string(),
            stats: None,
            marked: false,
            rex: false,
        })
    }

    #[test]
    fn board_opens_the_jam_board_link() {
        let api = StubApi::default();
        let runner = StubRunner::default();
        let action = Action::Board {
            worktree: "/w".to_string(),
        };

        assert_eq!(run(&action, &api, &runner), Ok(Outcome::Done));

        assert_eq!(
            *runner.calls.lock().unwrap(),
            vec![(
                "open".to_string(),
                vec!["jam-board://open?path=%2Fw".to_string()]
            )]
        );
        assert!(api.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn open_dismiss_and_delete_go_to_the_api() {
        let api = StubApi::default();
        let runner = StubRunner::default();
        let open = Action::Open {
            tool: "zed",
            worktree: "/w/a b".to_string(),
        };
        let dismiss = Action::Dismiss {
            worktree: "/w/a b".to_string(),
            number: 7,
        };
        let delete = Action::Delete {
            worktree: "/w/a b".to_string(),
            force: true,
        };

        assert_eq!(run(&open, &api, &runner), Ok(Outcome::Done));
        assert_eq!(run(&dismiss, &api, &runner), Ok(Outcome::Done));
        assert_eq!(run(&delete, &api, &runner), Ok(Outcome::Done));

        assert_eq!(
            *api.calls.lock().unwrap(),
            vec!["open zed /w/a b", "dismiss /w/a b 7", "remove /w/a b true"]
        );
        assert!(runner.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn review_runs_claude_in_the_rex_session_of_the_row() {
        let api = StubApi::default();
        let runner = StubRunner {
            replies: vec![
                (
                    "session.list",
                    r#"{"sessions":[{"session_id":"s1","label":"alice@o/r/feat"}]}"#,
                ),
                (
                    "client.list",
                    r#"{"clients":[{"client_id":"c1","connection_state":"connected","info":{"platform":"macos"}}]}"#,
                ),
            ],
            ..StubRunner::default()
        };
        let action = Action::Review {
            author: "alice".to_string(),
            row: feat(),
        };

        assert_eq!(run(&action, &api, &runner), Ok(Outcome::Done));

        let calls = runner.calls.lock().unwrap();

        assert_eq!(calls[1].0, "rex");
        assert_eq!(
            calls[1].1,
            [
                "run",
                "-s",
                "s1",
                "-c",
                "/w/feat",
                "--label",
                "review",
                "--",
                "claude",
                "/jam:review"
            ]
        );
    }

    #[test]
    fn check_branch_gives_a_notice_or_a_reset() {
        let api = StubApi::default();
        let up_to_date = StubRunner {
            replies: vec![("--abbrev-ref", "origin/feat\n"), ("--short", "aaa1111\n")],
            ..StubRunner::default()
        };
        let action = Action::CheckBranch {
            worktree: "/w/feat".to_string(),
            branch: "alice/feat".to_string(),
        };

        assert_eq!(
            run(&action, &api, &up_to_date),
            Ok(Outcome::Notice(
                "Already up to date with origin/feat".to_string()
            ))
        );

        let changed = StubRunner {
            replies: vec![
                ("--abbrev-ref", "origin/feat\n"),
                ("--short", "aaa1111\n"),
                ("--porcelain", " M a.rs\n"),
                ("@{upstream}", "aaa1111fff\n"),
            ],
            ..StubRunner::default()
        };

        assert!(matches!(
            run(&action, &api, &changed),
            Ok(Outcome::ConfirmReset(reset)) if reset.upstream == "origin/feat"
        ));
    }

    #[test]
    fn reset_branch_gives_a_notice() {
        let api = StubApi::default();
        let runner = StubRunner::default();
        let action = Action::ResetBranch(Reset {
            worktree: "/w/feat".to_string(),
            branch: "alice/feat".to_string(),
            upstream: "origin/feat".to_string(),
            from: "aaa1111".to_string(),
            to: "bbb2222".to_string(),
            target: "bbb2222fff".to_string(),
        });

        assert_eq!(
            run(&action, &api, &runner),
            Ok(Outcome::Notice(
                "Reset alice/feat to origin/feat (aaa1111 -> bbb2222)".to_string()
            ))
        );
        assert_eq!(
            runner.calls.lock().unwrap()[0].1,
            ["-C", "/w/feat", "reset", "--hard", "bbb2222fff"]
        );
    }

    #[test]
    fn rex_opens_the_session_labelled_after_the_row() {
        let api = StubApi::default();
        let runner = StubRunner {
            replies: vec![
                ("session.list", r#"{"sessions":[]}"#),
                ("session.create", r#"{"session_id":"s1"}"#),
                (
                    "client.list",
                    r#"{"clients":[{"client_id":"c1","connection_state":"connected","info":{"platform":"macos"}}]}"#,
                ),
            ],
            ..StubRunner::default()
        };
        let action = Action::Rex {
            author: "alice".to_string(),
            row: feat(),
        };

        assert_eq!(run(&action, &api, &runner), Ok(Outcome::Done));

        let calls = runner.calls.lock().unwrap();
        let create: serde_json::Value = serde_json::from_str(&calls[1].1[3]).unwrap();

        assert_eq!(create["label"], "alice@o/r/feat");
        assert_eq!(create["initial_windows"][0]["window_label"], "feat");
        assert_eq!(
            create["initial_windows"][0]["layout"]["block"]["options"]["cwd"],
            "/w/feat"
        );
        assert_eq!(
            calls.last().unwrap().1,
            vec!["-C", "c1", "do", "session.select", "session_id=s1"]
        );
    }
}
