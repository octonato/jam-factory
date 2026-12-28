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

//! Runs the key actions that call the server, Rex, git, `gh`, the browser or the file system.

use std::path::Path;

use crate::agents;
use crate::app::{Action, Outcome};
use crate::board::Row;
use crate::branch::{self, Check};
use crate::client::Api;
use crate::model::is_temp_worktree;
use crate::rex::{self, QuickTerminal};
use crate::runner::Runner;

/// The command a review tab runs.
const REVIEW: [&str; 2] = ["claude", "/jam:review"];

/// The command a Claude tab runs.
const CLAUDE: [&str; 1] = ["claude"];

/// Runs `action` with `api` and `runner`, and applies `quick_terminal` after a Rex switch.
/// Does nothing for `Lazygit`, `RefreshPrs`, `SaveHidden`, `ShowRepo` and `Quit`.
pub fn run(
    action: &Action,
    api: &dyn Api,
    runner: &dyn Runner,
    quick_terminal: QuickTerminal,
) -> Result<Outcome, String> {
    let home = std::env::home_dir();
    let block = std::env::var("REX_BLOCK").ok();
    let env = Env {
        home: home.as_deref(),
        block: block.as_deref(),
        quick_terminal,
    };

    run_with_env(action, api, runner, &env)
}

/// The home folder, the Rex block of the TUI, and what to do with the quick terminal after a switch.
struct Env<'a> {
    home: Option<&'a Path>,
    block: Option<&'a str>,
    quick_terminal: QuickTerminal,
}

impl<'a> Env<'a> {
    /// The context of the Rex session `label` of `worktree` in `main`, with the first window `window`.
    fn context(
        &self,
        label: &'a str,
        window: &'a str,
        worktree: &'a str,
        main: &'a str,
    ) -> rex::SessionContext<'a> {
        rex::SessionContext {
            label,
            window,
            worktree,
            main,
            home: self.home,
            block: self.block,
            quick_terminal: self.quick_terminal,
        }
    }
}

/// Runs `action` in the environment `env`.
fn run_with_env(
    action: &Action,
    api: &dyn Api,
    runner: &dyn Runner,
    env: &Env<'_>,
) -> Result<Outcome, String> {
    match action {
        Action::Open { tool, worktree } => api.open(tool, worktree).map(done),
        Action::Dismiss { worktree, number } => api.dismiss(worktree, *number).map(done),
        Action::ClearAgents { worktree } => {
            let cleared = agents::clear(Path::new(worktree))?;
            let files = if cleared == 1 { "file" } else { "files" };

            Ok(Outcome::Notice(format!(
                "Cleared {cleared} agent state {files} of {worktree}"
            )))
        }
        Action::Seen { main } => api.seen(main).map(done),
        Action::ListPrs { main } => list_prs(api, main).map(done),
        Action::ListIssues { main } => Ok(list_issues(api, main)),
        Action::Delete { worktree, force } => api
            .remove(worktree, *force)
            .map(|()| Outcome::Deleted(worktree.clone())),
        Action::Page(page) => open_url(runner, &api.page_url(page)).map(done),
        Action::BranchPr { worktree } => Ok(open_branch_pr(runner, worktree)),
        Action::Browse { url } => open_url(runner, url).map(done),
        Action::Float { label, folder } => {
            rex::open_floating(runner, env.block, label, folder).map(done)
        }
        Action::Rex { author, row } => {
            let (label, window) = session(author, row);

            let context = env.context(&label, window, &row.worktree, &row.main);
            rex::open_session(runner, &context).map(done)
        }
        Action::Review { author, row } => {
            let (label, window) = session(author, row);

            let context = env.context(&label, window, &row.worktree, &row.main);
            rex::run_in_session(runner, &context, "review", &REVIEW).map(done)
        }
        Action::Claude { author, row } => {
            let (label, window) = session(author, row);

            let context = env.context(&label, window, &row.worktree, &row.main);
            rex::run_in_session(runner, &context, "claude", &CLAUDE).map(done)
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
        Action::Checkout {
            main,
            org,
            repo,
            pr,
            review,
        } => {
            let worktree = api.checkout(main, pr.number)?;

            if is_temp_worktree(&worktree) {
                return Ok(Outcome::Notice(format!(
                    "PR #{} is checked out in an agent worktree at {worktree}",
                    pr.number
                )));
            }

            let label = rex::label(&pr.author, org, repo, &pr.branch);
            let window = rex::last_segment(&pr.branch);

            let context = env.context(&label, window, &worktree, main);
            if *review {
                rex::run_in_session(runner, &context, "review", &REVIEW)
            } else {
                rex::open_session(runner, &context)
            }
            .map(done)
        }
        Action::NewWorktree(new) => {
            let parent = new.parent.as_ref().map(|parent| parent.worktree.as_str());
            let worktree = api.add_worktree(&new.main, &new.name, new.issue, parent)?;
            let label = rex::label(&new.author, &new.org, &new.repo, &new.name);

            let context = env.context(&label, &new.name, &worktree, &new.main);
            rex::open_session(runner, &context).map(done)
        }
        Action::Lazygit { .. }
        | Action::RefreshPrs
        | Action::SaveHidden(_)
        | Action::ShowRepo { .. }
        | Action::Quit => Ok(Outcome::Done),
    }
}

fn done(_: ()) -> Outcome {
    Outcome::Done
}

/// Lists the PRs of the main checkout `main` with `gh`. A reply error comes back with the path of `main`.
fn list_prs(api: &dyn Api, main: &str) -> Result<(), String> {
    match api.prs(main, false)?.error {
        Some(error) => Err(format!("{main}: {error}")),
        None => Ok(()),
    }
}

/// Lists the open issues of the main checkout `main`. A failure comes back with `main`.
fn list_issues(api: &dyn Api, main: &str) -> Outcome {
    let main = main.to_string();

    match api.issues(&main) {
        Ok(issues) => Outcome::Issues { main, issues },
        Err(error) => Outcome::IssuesFailed { main, error },
    }
}

/// The label of the Rex session of `row` by `author`, and the label of its first window.
fn session<'a>(author: &str, row: &'a Row) -> (String, &'a str) {
    let label = rex::label(author, &row.org, &row.repo, &row.branch);

    (label, rex::last_segment(&row.branch))
}

/// Opens the PR of the branch of `worktree` with `gh`, run in `worktree`. A `gh` failure gives its error as a notice.
fn open_branch_pr(runner: &dyn Runner, worktree: &str) -> Outcome {
    let args = ["pr", "view", "--web"].map(str::to_string);

    match runner.run_in(worktree, "gh", &args) {
        Ok(_) => Outcome::Done,
        Err(error) => Outcome::Notice(error),
    }
}

/// Opens `url` with the macOS `open` command.
fn open_url(runner: &dyn Runner, url: &str) -> Result<(), String> {
    runner
        .run("open", &[url.to_string()])
        .map(|_| ())
        .map_err(|error| format!("open {url} failed: {error}"))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::app::{NewWorktree, Parent};
    use crate::branch::Reset;
    use crate::client::Page;
    use crate::model::{
        Ci, Issue, Marks, Pr, PrsReply, RepoGithub, ReposReply, Review, WorktreeStats,
    };

    fn run(action: &Action, api: &dyn Api, runner: &dyn Runner) -> Result<Outcome, String> {
        let home = tempfile::tempdir().unwrap();
        let env = Env {
            home: Some(home.path()),
            block: Some("b1"),
            quick_terminal: QuickTerminal::Reopen,
        };

        run_with_env(action, api, runner, &env)
    }

    /// The `target.resolve` reply that places the TUI's block `b1` in a session of the main window.
    const MAIN_WINDOW: (&str, &str) = (
        "target.resolve",
        r#"{"results":[{"query":"b1","status":"resolved","target":{"kind":"session","label":"jam-board"}}]}"#,
    );

    /// A runner that records its calls. It returns the stdout of the first reply whose key matches an arg.
    #[derive(Default)]
    struct StubRunner {
        replies: Vec<(&'static str, &'static str)>,
        /// The error every call gives.
        failure: Option<&'static str>,
        calls: Mutex<Vec<(String, Vec<String>)>>,
        /// The folders of the calls of `run_in`.
        folders: Mutex<Vec<String>>,
    }

    impl Runner for StubRunner {
        fn run(&self, program: &str, args: &[String]) -> Result<String, String> {
            self.calls
                .lock()
                .unwrap()
                .push((program.to_string(), args.to_vec()));

            if let Some(failure) = self.failure {
                return Err(failure.to_string());
            }

            let reply = self
                .replies
                .iter()
                .find(|(key, _)| args.iter().any(|arg| arg == key))
                .map_or("", |(_, reply)| reply);

            Ok(reply.to_string())
        }

        fn run_in(&self, folder: &str, program: &str, args: &[String]) -> Result<String, String> {
            self.folders.lock().unwrap().push(folder.to_string());
            self.run(program, args)
        }
    }

    /// An `Api` that records its calls.
    #[derive(Default)]
    struct StubApi {
        calls: Mutex<Vec<String>>,
        /// The path a checkout gives, or `/s/o/r/feat` when `None`.
        checked_out: Option<&'static str>,
        /// The error of the PR listing reply.
        prs_error: Option<&'static str>,
        /// The transport error of the PR listing.
        prs_failure: Option<&'static str>,
        /// The error of the issue listing.
        issues_failure: Option<&'static str>,
        /// The error of a worktree creation.
        add_failure: Option<&'static str>,
    }

    impl Api for StubApi {
        fn repos(&self) -> Result<ReposReply, String> {
            unreachable!("actions never read the repos")
        }

        fn prs(&self, main: &str, cached: bool) -> Result<PrsReply, String> {
            assert!(!cached, "actions never read the cached PRs");
            self.calls.lock().unwrap().push(format!("list {main}"));

            if let Some(failure) = self.prs_failure {
                return Err(failure.to_string());
            }

            Ok(PrsReply {
                error: self.prs_error.map(str::to_string),
                prs: Some(Vec::new()),
            })
        }

        fn issues(&self, main: &str) -> Result<Vec<Issue>, String> {
            self.calls.lock().unwrap().push(format!("issues {main}"));

            if let Some(failure) = self.issues_failure {
                return Err(failure.to_string());
            }

            Ok(vec![issue()])
        }

        fn marks(&self) -> Result<Marks, String> {
            unreachable!("actions never read the marks")
        }

        fn worktree_stats(&self, _worktree: &str) -> Result<WorktreeStats, String> {
            unreachable!("actions never read the stats")
        }

        fn github(&self, _main: &str, _cached: bool) -> Result<Option<RepoGithub>, String> {
            unreachable!("actions never read the GitHub data")
        }

        fn checkout(&self, main: &str, number: u64) -> Result<String, String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("checkout {main} {number}"));
            Ok(self.checked_out.unwrap_or("/s/o/r/feat").to_string())
        }

        fn add_worktree(
            &self,
            main: &str,
            name: &str,
            issue: Option<u64>,
            parent: Option<&str>,
        ) -> Result<String, String> {
            let parent = parent.map_or_else(String::new, |parent| format!(" from {parent}"));

            self.calls
                .lock()
                .unwrap()
                .push(format!("add {main} {name} {issue:?}{parent}"));

            match self.add_failure {
                Some(failure) => Err(failure.to_string()),
                None => Ok(format!("/s/o/r/{name}")),
            }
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

        fn seen(&self, main: &str) -> Result<(), String> {
            self.calls.lock().unwrap().push(format!("seen {main}"));
            Ok(())
        }

        fn remove(&self, worktree: &str, force: bool) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("remove {worktree} {force}"));
            Ok(())
        }

        fn page_url(&self, page: &Page) -> String {
            format!("http://board/{page:?}")
        }
    }

    /// The open issue 12 of `o/r`, by alice.
    fn issue() -> Issue {
        Issue {
            number: 12,
            title: "feat(tui): add issues".to_string(),
            author: "alice".to_string(),
            assignees: vec!["bob".to_string()],
            body: "Add an Issues tab.".to_string(),
            url: "https://github.com/o/r/issues/12".to_string(),
            slug: "add-issues-12".to_string(),
        }
    }

    /// The row of `/w/feat` on `alice/feat` of `o/r`.
    fn feat() -> Box<Row> {
        Box::new(Row {
            worktree: "/w/feat".to_string(),
            main: "/s/o/r/main".to_string(),
            org: "o".to_string(),
            repo: "r".to_string(),
            branch: "alice/feat".to_string(),
            parent: None,
            pr: None,
            author: "alice".to_string(),
            stats: None,
            marked: false,
            to_submit: false,
            rex: false,
            agents: Vec::new(),
        })
    }

    /// The action that opens the PR of the branch of `/w/feat`.
    fn branch_pr() -> Action {
        Action::BranchPr {
            worktree: "/w/feat".to_string(),
        }
    }

    #[test]
    fn branch_pr_opens_the_pr_of_the_branch_with_gh_in_the_worktree() {
        let api = StubApi::default();
        let runner = StubRunner::default();

        assert_eq!(run(&branch_pr(), &api, &runner), Ok(Outcome::Done));

        let calls = runner.calls.lock().unwrap();

        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "gh");
        assert_eq!(calls[0].1, ["pr", "view", "--web"]);
        assert_eq!(*runner.folders.lock().unwrap(), ["/w/feat"]);
        assert!(api.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn branch_pr_gives_the_gh_error_as_a_notice() {
        let api = StubApi::default();
        let runner = StubRunner {
            failure: Some("no pull requests found for branch \"alice/feat\""),
            ..StubRunner::default()
        };

        assert_eq!(
            run(&branch_pr(), &api, &runner),
            Ok(Outcome::Notice(
                "no pull requests found for branch \"alice/feat\"".to_string()
            ))
        );
    }

    #[test]
    fn page_opens_the_dashboard_page_in_the_browser() {
        let api = StubApi::default();
        let runner = StubRunner::default();
        let page = Page::Pr {
            main: "/s".to_string(),
            number: 7,
        };

        assert_eq!(
            run(&Action::Page(page.clone()), &api, &runner),
            Ok(Outcome::Done)
        );

        assert_eq!(
            *runner.calls.lock().unwrap(),
            vec![("open".to_string(), vec![api.page_url(&page)])]
        );
        assert!(api.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn browse_opens_the_url_in_the_browser() {
        let api = StubApi::default();
        let runner = StubRunner::default();
        let action = Action::Browse {
            url: "https://github.com/o/r/pull/7".to_string(),
        };

        assert_eq!(run(&action, &api, &runner), Ok(Outcome::Done));

        assert_eq!(
            *runner.calls.lock().unwrap(),
            vec![(
                "open".to_string(),
                vec!["https://github.com/o/r/pull/7".to_string()]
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
        assert_eq!(
            run(&delete, &api, &runner),
            Ok(Outcome::Deleted("/w/a b".to_string()))
        );

        assert_eq!(
            *api.calls.lock().unwrap(),
            vec!["open zed /w/a b", "dismiss /w/a b 7", "remove /w/a b true"]
        );
        assert!(runner.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn seen_calls_the_api() {
        let api = StubApi::default();
        let runner = StubRunner::default();
        let action = Action::Seen {
            main: "/s/o/r/main".to_string(),
        };

        assert_eq!(run(&action, &api, &runner), Ok(Outcome::Done));

        assert_eq!(*api.calls.lock().unwrap(), vec!["seen /s/o/r/main"]);
        assert!(runner.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn list_prs_lists_fresh_and_reports_errors() {
        let runner = StubRunner::default();
        let action = Action::ListPrs {
            main: "/s/o/r/main".to_string(),
        };

        let api = StubApi::default();

        assert_eq!(run(&action, &api, &runner), Ok(Outcome::Done));
        assert_eq!(*api.calls.lock().unwrap(), vec!["list /s/o/r/main"]);

        let reply_error = StubApi {
            prs_error: Some("not logged in"),
            ..StubApi::default()
        };

        assert_eq!(
            run(&action, &reply_error, &runner),
            Err("/s/o/r/main: not logged in".to_string())
        );

        let transport_error = StubApi {
            prs_failure: Some("jam-factory-server not reachable on port 9"),
            ..StubApi::default()
        };

        assert_eq!(
            run(&action, &transport_error, &runner),
            Err("jam-factory-server not reachable on port 9".to_string())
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
                MAIN_WINDOW,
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
    fn review_and_claude_create_the_missing_rex_session_of_the_row() {
        let author = "alice".to_string();
        let review = Action::Review {
            author: author.clone(),
            row: feat(),
        };
        let claude = Action::Claude {
            author,
            row: feat(),
        };

        for (action, tab, command) in [
            (review, "review", vec!["claude", "/jam:review"]),
            (claude, "claude", vec!["claude"]),
        ] {
            let api = StubApi::default();
            let runner = empty_rex();

            assert_eq!(run(&action, &api, &runner), Ok(Outcome::Done));

            let calls = runner.calls.lock().unwrap();
            let new = [
                "new",
                "alice@o/r/feat",
                "--window",
                tab,
                "--cwd",
                "/w/feat",
                "--json",
                "--",
            ];

            assert_eq!(calls[1].0, "rex");
            assert_eq!(calls[1].1, [&new[..], &command].concat());
            assert!(calls.iter().all(|(_, args)| args[0] != "run"), "{calls:?}");
            assert_eq!(
                calls.last().unwrap().1,
                ["-C", "c1", "do", "session.select", "session_id=s1"]
            );
        }
    }

    #[test]
    fn claude_adds_a_tab_to_the_rex_session_of_the_row() {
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
                MAIN_WINDOW,
            ],
            ..StubRunner::default()
        };
        let action = Action::Claude {
            author: "alice".to_string(),
            row: feat(),
        };

        assert_eq!(run(&action, &api, &runner), Ok(Outcome::Done));

        assert_eq!(
            runner.calls.lock().unwrap()[1].1,
            [
                "run", "-s", "s1", "-c", "/w/feat", "--label", "claude", "--", "claude"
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

    /// A runner whose Rex server has no session and one connected Mac app.
    fn empty_rex() -> StubRunner {
        StubRunner {
            replies: vec![
                ("session.list", r#"{"sessions":[]}"#),
                ("session.create", r#"{"session_id":"s1"}"#),
                ("new", r#"{"session_id":"s1"}"#),
                (
                    "client.list",
                    r#"{"clients":[{"client_id":"c1","connection_state":"connected","info":{"platform":"macos"}}]}"#,
                ),
                MAIN_WINDOW,
            ],
            ..StubRunner::default()
        }
    }

    /// The checkout of alice's PR 7 on `alice/feat` of `o/r`, reviewed when `review`.
    fn checkout(review: bool) -> Action {
        Action::Checkout {
            main: "/s/o/r/main".to_string(),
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
            review,
        }
    }

    #[test]
    fn checkout_opens_the_rex_session_of_the_pr_in_the_new_worktree() {
        let api = StubApi::default();
        let runner = empty_rex();

        assert_eq!(run(&checkout(false), &api, &runner), Ok(Outcome::Done));

        assert_eq!(*api.calls.lock().unwrap(), vec!["checkout /s/o/r/main 7"]);

        let calls = runner.calls.lock().unwrap();
        let create: serde_json::Value = serde_json::from_str(&calls[1].1[3]).unwrap();

        assert_eq!(create["label"], "alice@o/r/feat");
        assert_eq!(create["initial_windows"][0]["window_label"], "feat");
        assert_eq!(
            create["initial_windows"][0]["layout"]["block"]["options"]["cwd"],
            "/s/o/r/feat"
        );
        assert!(calls.iter().all(|(_, args)| args[0] != "run"), "{calls:?}");
    }

    #[test]
    fn checkout_into_an_agent_worktree_gives_a_notice_and_opens_no_rex_session() {
        let api = StubApi {
            checked_out: Some("/tmp/agent/r"),
            ..StubApi::default()
        };
        let runner = empty_rex();

        assert_eq!(
            run(&checkout(true), &api, &runner),
            Ok(Outcome::Notice(
                "PR #7 is checked out in an agent worktree at /tmp/agent/r".to_string()
            ))
        );
        assert!(runner.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn checkout_with_review_runs_claude_in_the_new_worktree() {
        let api = StubApi::default();
        let runner = empty_rex();

        assert_eq!(run(&checkout(true), &api, &runner), Ok(Outcome::Done));

        let calls = runner.calls.lock().unwrap();

        assert_eq!(
            calls[1].1,
            [
                "new",
                "alice@o/r/feat",
                "--window",
                "review",
                "--cwd",
                "/s/o/r/feat",
                "--json",
                "--",
                "claude",
                "/jam:review"
            ]
        );
        assert!(calls.iter().all(|(_, args)| args[0] != "run"), "{calls:?}");
    }

    /// The creation of the worktree `name` by alice in `o/r`, for the issue `issue` if any.
    fn new_worktree(name: &str, issue: Option<u64>) -> Action {
        Action::NewWorktree(NewWorktree {
            main: "/s/o/r/main".to_string(),
            org: "o".to_string(),
            repo: "r".to_string(),
            author: "alice".to_string(),
            name: name.to_string(),
            issue,
            parent: None,
        })
    }

    #[test]
    fn new_worktree_creates_the_worktree_and_opens_its_rex_session() {
        let api = StubApi::default();
        let runner = empty_rex();

        assert_eq!(
            run(&new_worktree("fix", None), &api, &runner),
            Ok(Outcome::Done)
        );

        assert_eq!(*api.calls.lock().unwrap(), vec!["add /s/o/r/main fix None"]);

        let calls = runner.calls.lock().unwrap();
        let create: serde_json::Value = serde_json::from_str(&calls[1].1[3]).unwrap();

        assert_eq!(create["label"], "alice@o/r/fix");
        assert_eq!(create["initial_windows"][0]["window_label"], "fix");
        assert_eq!(
            create["initial_windows"][0]["layout"]["block"]["options"]["cwd"],
            "/s/o/r/fix"
        );
        assert_eq!(
            calls.last().unwrap().1,
            vec!["-C", "c1", "do", "session.select", "session_id=s1"]
        );
    }

    #[test]
    fn new_worktree_passes_the_issue() {
        let api = StubApi::default();
        let runner = empty_rex();

        assert_eq!(
            run(&new_worktree("add-issues-12", Some(12)), &api, &runner),
            Ok(Outcome::Done)
        );

        assert_eq!(
            *api.calls.lock().unwrap(),
            vec!["add /s/o/r/main add-issues-12 Some(12)"]
        );
    }

    #[test]
    fn new_worktree_passes_the_parent() {
        let api = StubApi::default();
        let runner = empty_rex();

        let Action::NewWorktree(mut new) = new_worktree("child", None) else {
            unreachable!()
        };
        new.parent = Some(Parent {
            worktree: "/s/o/r/feat".to_string(),
            branch: "alice/feat".to_string(),
        });

        assert_eq!(
            run(&Action::NewWorktree(new), &api, &runner),
            Ok(Outcome::Done)
        );

        assert_eq!(
            *api.calls.lock().unwrap(),
            vec!["add /s/o/r/main child None from /s/o/r/feat"]
        );
    }

    #[test]
    fn a_failed_worktree_creation_opens_no_rex_session() {
        let api = StubApi {
            add_failure: Some("git failed"),
            ..StubApi::default()
        };
        let runner = empty_rex();

        assert_eq!(
            run(&new_worktree("fix", None), &api, &runner),
            Err("git failed".to_string())
        );
        assert!(runner.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn list_issues_gives_the_issues_or_the_error() {
        let runner = StubRunner::default();
        let action = Action::ListIssues {
            main: "/s/o/r/main".to_string(),
        };

        let api = StubApi::default();

        assert_eq!(
            run(&action, &api, &runner),
            Ok(Outcome::Issues {
                main: "/s/o/r/main".to_string(),
                issues: vec![issue()],
            })
        );
        assert_eq!(*api.calls.lock().unwrap(), vec!["issues /s/o/r/main"]);

        let failing = StubApi {
            issues_failure: Some("gh: not logged in"),
            ..StubApi::default()
        };

        assert_eq!(
            run(&action, &failing, &runner),
            Ok(Outcome::IssuesFailed {
                main: "/s/o/r/main".to_string(),
                error: "gh: not logged in".to_string(),
            })
        );
        assert!(runner.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn float_opens_a_floating_shell_over_the_window_of_the_tui() {
        let api = StubApi::default();
        let runner = StubRunner {
            replies: vec![
                ("inspect", r#"{"block":{"window_id":"w1"}}"#),
                (
                    "session.new_layer",
                    r#"{"layer_id":"l1","block_ids":["b2"],"revision":1}"#,
                ),
            ],
            ..StubRunner::default()
        };
        let action = Action::Float {
            label: "feat".to_string(),
            folder: "/w/feat".to_string(),
        };

        assert_eq!(run(&action, &api, &runner), Ok(Outcome::Done));

        let calls = runner.calls.lock().unwrap();
        let layer: serde_json::Value = serde_json::from_str(&calls[1].1[5]).unwrap();

        assert_eq!(
            calls[1].1[..5],
            ["api", "call", "-s", "b1", "session.new_layer"]
        );
        assert_eq!(layer["window_id"], "w1");
        assert_eq!(layer["layout"]["block"]["label"], "feat");
        assert_eq!(layer["layout"]["block"]["options"]["cwd"], "/w/feat");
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
                MAIN_WINDOW,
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

    #[test]
    fn all_session_creation_actions_pass_the_configured_main_checkout() {
        let home = tempfile::tempdir().unwrap();
        let main = home.path().join("Code/o/r/main");
        let template = home.path().join("bad template.json");
        std::fs::create_dir_all(home.path().join(".jam-factory")).unwrap();
        std::fs::write(&template, "invalid template").unwrap();
        std::fs::write(
            home.path().join(".jam-factory/config.json"),
            serde_json::json!({
                "repos": {"o/r": {"location": main, "rexTemplate": template}}
            })
            .to_string(),
        )
        .unwrap();
        let mut row = feat();
        row.main = main.to_str().unwrap().to_string();
        let mut checkout = checkout(false);
        if let Action::Checkout {
            main: checkout_main,
            ..
        } = &mut checkout
        {
            *checkout_main = row.main.clone();
        }
        let mut review_checkout = checkout.clone();
        if let Action::Checkout { review, .. } = &mut review_checkout {
            *review = true;
        }
        let actions = [
            Action::Rex {
                author: "me".to_string(),
                row: row.clone(),
            },
            Action::Review {
                author: "me".to_string(),
                row: row.clone(),
            },
            Action::Claude {
                author: "me".to_string(),
                row: row.clone(),
            },
            checkout,
            review_checkout,
        ];
        for action in actions {
            let runner = StubRunner {
                replies: vec![("session.list", r#"{"sessions":[]}"#)],
                ..StubRunner::default()
            };
            let env = Env {
                home: Some(home.path()),
                block: None,
                quick_terminal: QuickTerminal::Reopen,
            };
            let error = run_with_env(&action, &StubApi::default(), &runner, &env).unwrap_err();
            assert!(error.contains(template.to_str().unwrap()), "{error}");
            assert_eq!(runner.calls.lock().unwrap().len(), 1);
        }
    }
}
