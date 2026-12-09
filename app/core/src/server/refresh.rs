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

//! Brings the PR branch of a linked worktree to the PR head with `git` and `gh`.
//! Route: `POST /api/worktrees/refresh?path=<worktree>&number=<N>`.

use std::path::Path;
use std::sync::{LazyLock, Mutex, PoisonError};

use jam_factory_store::git::GitMode;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::api::{json_response, query_field, same_origin, segments};
use super::http::{Request, Response};
use super::prs::{Head, Runner, SystemRunner, pr_number};
use super::repos::RepoList;
use super::watch::Watches;
use super::worktrees::linked_worktree;

const TEXT: &str = "text/plain; charset=utf-8";

/// The fields that `gh pr view` prints for the pull request to refresh.
const VIEW_FIELDS: &str = "state,headRefName,headRefOid,headRepositoryOwner,isCrossRepository";

/// The lock that one refresh holds from its first call to its last.
static REFRESH_LOCK: LazyLock<Mutex<()>> = LazyLock::new(Mutex::default);

/// How a refresh brought the branch to the PR head.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    Current,
    FastForward,
    Reset,
}

/// A refreshed branch: the outcome and the new head, the full sha of the PR head.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refreshed {
    pub outcome: Outcome,
    pub head: String,
}

/// A refresh that stopped: the HTTP status, 409 or 500, and the plain-text reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub status: u16,
    pub message: String,
}

/// The pull request to refresh, in the output of `gh pr view`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ViewedPr {
    state: String,
    head_ref_oid: String,
    #[serde(flatten)]
    head: Head,
}

/// Answers `POST /api/worktrees/refresh` with `repos`, and keeps the new HEAD in `watches`.
pub fn post(repos: &dyn RepoList, watches: &Watches, request: &Request) -> Response {
    post_with(repos, watches, request, &SystemRunner { bin: None })
}

/// Answers `POST /api/worktrees/refresh` with `repos`, running `git` and `gh` with `runner`, and keeps the new HEAD in `watches`.
pub fn post_with(
    repos: &dyn RepoList,
    watches: &Watches,
    request: &Request,
    runner: &dyn Runner,
) -> Response {
    if !same_origin(request) {
        return Response::error(403);
    }

    let segments = segments(&request.target);

    let ["", "api", "worktrees", "refresh"] = segments.as_slice() else {
        return Response::error(404);
    };

    let Some(path) = query_field(&request.target, "path") else {
        return Response::error(404);
    };

    let Some(pr) = pr_number(&request.target) else {
        return Response::error(404);
    };

    let Some((_, worktree)) = linked_worktree(repos, Path::new(&path)) else {
        return Response::error(404);
    };

    let Some(branch) = &worktree.branch else {
        return text_response(409, "The worktree has no branch");
    };

    match refresh_branch(Path::new(&worktree.path), branch, pr, runner) {
        Ok(Refreshed { outcome, head }) => {
            watches.refreshed(&worktree.path, pr, &head);

            json_response(&json!({ "outcome": outcome, "head": head }))
        }
        Err(Failure { status, message }) => text_response(status, &message),
    }
}

/// Brings `branch` in `worktree` to the head of the PR `pr`, running `git` and `gh` with `runner`.
pub fn refresh_branch(
    worktree: &Path,
    branch: &str,
    pr: u64,
    runner: &dyn Runner,
) -> Result<Refreshed, Failure> {
    let _refreshing = REFRESH_LOCK.lock().unwrap_or_else(PoisonError::into_inner);

    let git = |mode: GitMode, args: &[&str]| runner.git(worktree, mode, args).map_err(server_error);

    check_clean(worktree, runner)?;
    let pr_head = check_pr(worktree, branch, pr, runner)?;

    let remote = base_remote(&git(GitMode::Safe, &["remote"])?);
    let pull_ref = format!("refs/pull/{pr}/head");

    git(GitMode::NoHooks, &["fetch", remote, &pull_ref])?;

    let fetched = git(GitMode::Safe, &["rev-parse", "FETCH_HEAD"])?;
    let fetched = fetched.trim();

    if fetched != pr_head {
        return Err(conflict(format!(
            "The fetched head {fetched} is not the head of PR #{pr}, {pr_head}. Try again."
        )));
    }

    let local_head = git(GitMode::Safe, &["rev-parse", "HEAD"])?
        .trim()
        .to_string();

    check_branch(worktree, branch, runner)?;

    if local_head == pr_head {
        return Ok(Refreshed {
            outcome: Outcome::Current,
            head: pr_head,
        });
    }

    let is_ancestor = ["merge-base", "--is-ancestor", &local_head, &pr_head];

    if runner.git(worktree, GitMode::Safe, &is_ancestor).is_ok() {
        git(GitMode::Safe, &["merge", "--ff-only", &pr_head])?;

        return Ok(Refreshed {
            outcome: Outcome::FastForward,
            head: pr_head,
        });
    }

    let commit = format!("repos/{{owner}}/{{repo}}/commits/{local_head}");

    if let Err(error) = runner.run(worktree, "gh", &["api", &commit]) {
        return Err(conflict(format!(
            "{branch} has commits GitHub does not have. A reset would lose them.\n{error}"
        )));
    }

    let head = git(GitMode::Safe, &["rev-parse", "HEAD"])?;

    if head.trim() != local_head {
        return Err(conflict("HEAD moved during the refresh".to_string()));
    }

    let reset = ["reset", "--keep", &pr_head];

    if let Err(error) = runner.git(worktree, GitMode::Safe, &reset) {
        return Err(match check_clean(worktree, runner) {
            Err(refusal) if refusal.status == 409 => refusal,
            _ => server_error(error),
        });
    }

    Ok(Refreshed {
        outcome: Outcome::Reset,
        head: pr_head,
    })
}

/// Fails unless `git status` in `worktree` lists no change, untracked files included.
fn check_clean(worktree: &Path, runner: &dyn Runner) -> Result<(), Failure> {
    let status = ["status", "--porcelain", "--untracked-files=all"];

    let changes = runner
        .git(worktree, GitMode::Safe, &status)
        .map_err(server_error)?;
    let changes = changes.trim_end();

    if !changes.is_empty() {
        return Err(conflict(format!(
            "The worktree has uncommitted changes:\n{changes}"
        )));
    }

    Ok(())
}

/// The head sha of the PR `pr`, or a failure unless the PR is open and `branch` is its local branch.
fn check_pr(
    worktree: &Path,
    branch: &str,
    pr: u64,
    runner: &dyn Runner,
) -> Result<String, Failure> {
    let number = pr.to_string();
    let view = ["pr", "view", &number, "--json", VIEW_FIELDS];

    let json = runner.run(worktree, "gh", &view).map_err(server_error)?;
    let viewed: ViewedPr = serde_json::from_str(&json)
        .map_err(|error| server_error(format!("Cannot parse the gh pr view output: {error}")))?;

    if viewed.state != "OPEN" {
        return Err(conflict(format!("PR #{pr} is {}", viewed.state)));
    }

    if viewed.head.local_branch() != branch {
        return Err(conflict(format!("{branch} is not the branch of PR #{pr}")));
    }

    Ok(viewed.head_ref_oid)
}

/// Fails unless HEAD in `worktree` is on `branch`.
fn check_branch(worktree: &Path, branch: &str, runner: &dyn Runner) -> Result<(), Failure> {
    let symbolic = ["rev-parse", "--symbolic-full-name", "HEAD"];

    let head = runner
        .git(worktree, GitMode::Safe, &symbolic)
        .map_err(server_error)?;
    let head = head.trim();
    let head = head.strip_prefix("refs/heads/").unwrap_or(head);

    if head != branch {
        return Err(conflict(format!(
            "The worktree has {head} checked out, not {branch}"
        )));
    }

    Ok(())
}

/// The remote of the base repository in the `git remote` output `remotes`: `upstream` when listed, else `origin`.
fn base_remote(remotes: &str) -> &'static str {
    if remotes.lines().any(|remote| remote == "upstream") {
        "upstream"
    } else {
        "origin"
    }
}

/// The 409 failure with the reason `message`.
fn conflict(message: String) -> Failure {
    Failure {
        status: 409,
        message,
    }
}

/// The 500 failure with the error `message`.
fn server_error(message: String) -> Failure {
    Failure {
        status: 500,
        message,
    }
}

/// A plain-text reply with `status` and the body `text`.
fn text_response(status: u16, text: &str) -> Response {
    Response::new(status, TEXT, text.as_bytes().to_vec())
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::fs;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::thread;
    use std::time::Duration;

    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    use serde_json::{Value, json};

    use super::*;
    use crate::server::repos::FixedRepos;
    use crate::server::watch::Watch;

    const TIMEOUT: Duration = Duration::from_secs(5);

    /// The time a second refresh gets to reach the runner while the first one waits on it.
    const OVERLAP: Duration = Duration::from_millis(200);

    const WORKTREE: &str = "/s/o/r/fix";

    const PR: u64 = 12;

    /// A runner call: the folder, the program and its arguments.
    type Call = (PathBuf, String, Vec<String>);

    /// A runner reply: the stdout, or the error.
    type Reply = Result<String, String>;

    /// A runner that records each call and replies from a queue.
    struct StubRunner {
        calls: Mutex<Vec<Call>>,
        replies: Mutex<VecDeque<Reply>>,
    }

    impl StubRunner {
        fn new(replies: Vec<Reply>) -> StubRunner {
            StubRunner {
                calls: Mutex::new(Vec::new()),
                replies: Mutex::new(replies.into()),
            }
        }

        fn calls(&self) -> Vec<Call> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl Runner for StubRunner {
        fn run_with(
            &self,
            dir: &Path,
            program: &str,
            args: &[&str],
            _env: &[(&str, &str)],
        ) -> Result<String, String> {
            let call = (dir.to_path_buf(), program.to_string(), strings(args));
            self.calls.lock().unwrap().push(call);

            let reply = self.replies.lock().unwrap().pop_front();
            reply.unwrap_or_else(|| Err(format!("no reply for {program} {args:?}")))
        }
    }

    /// A runner that signals each call on `started`, then replies as `stub` once the sender of `released` is dropped.
    struct GatedRunner {
        stub: StubRunner,
        started: Sender<()>,
        released: Mutex<Receiver<()>>,
    }

    impl Runner for GatedRunner {
        fn run_with(
            &self,
            dir: &Path,
            program: &str,
            args: &[&str],
            env: &[(&str, &str)],
        ) -> Result<String, String> {
            self.started.send(()).unwrap();
            let _ = self.released.lock().unwrap().recv();

            self.stub.run_with(dir, program, args, env)
        }
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    fn ok(text: &str) -> Reply {
        Ok(text.to_string())
    }

    fn err(text: &str) -> Reply {
        Err(text.to_string())
    }

    /// The `gh pr view` output of a PR in `state` on the branch `head` of the repository of `owner`, cross-repo when `cross`, with the head sha `aaa`.
    fn pr_json(state: &str, head: &str, owner: &str, cross: bool) -> String {
        json!({
            "state": state,
            "headRefName": head,
            "headRefOid": "aaa",
            "headRepositoryOwner": { "id": format!("U_{owner}"), "login": owner },
            "isCrossRepository": cross,
        })
        .to_string()
    }

    /// The replies up to the branch of HEAD, with the `gh pr view` output `view`, the PR head `aaa`, the local head `local` and HEAD on `branch`.
    fn replies_with(view: &str, local: &str, branch: &str) -> Vec<Reply> {
        vec![
            ok(""),
            ok(view),
            ok("origin\nupstream\n"),
            ok(""),
            ok("aaa\n"),
            ok(&format!("{local}\n")),
            ok(&format!("refs/heads/{branch}\n")),
        ]
    }

    /// The replies up to the branch of HEAD for the open same-repo PR on `fix`, with the local head `local`.
    fn replies(local: &str) -> Vec<Reply> {
        replies_with(&pr_json("OPEN", "fix", "alice", false), local, "fix")
    }

    /// The call of git in `mode` with `args` in the worktree.
    fn git_call(mode: GitMode, args: &[&str]) -> Call {
        let all = [mode.options().as_slice(), args].concat();

        (PathBuf::from(WORKTREE), "git".to_string(), strings(&all))
    }

    /// The call of gh with `args` in the worktree.
    fn gh_call(args: &[&str]) -> Call {
        (PathBuf::from(WORKTREE), "gh".to_string(), strings(args))
    }

    /// Refreshes `branch` in the worktree to the head of PR 12 with `runner`.
    fn refresh(branch: &str, runner: &dyn Runner) -> Result<Refreshed, Failure> {
        refresh_branch(Path::new(WORKTREE), branch, PR, runner)
    }

    /// The refresh with `outcome` to the head `aaa`.
    fn refreshed(outcome: Outcome) -> Result<Refreshed, Failure> {
        Ok(Refreshed {
            outcome,
            head: "aaa".to_string(),
        })
    }

    /// The refresh that failed with `status` and `message`.
    fn failed(status: u16, message: &str) -> Result<Refreshed, Failure> {
        Err(Failure {
            status,
            message: message.to_string(),
        })
    }

    #[test]
    fn returns_current_when_the_head_is_the_pr_head() {
        let runner = StubRunner::new(replies("aaa"));

        assert_eq!(refresh("fix", &runner), refreshed(Outcome::Current));
        assert_eq!(
            runner.calls(),
            [
                git_call(
                    GitMode::Safe,
                    &["status", "--porcelain", "--untracked-files=all"]
                ),
                gh_call(&[
                    "pr",
                    "view",
                    "12",
                    "--json",
                    "state,headRefName,headRefOid,headRepositoryOwner,isCrossRepository",
                ]),
                git_call(GitMode::Safe, &["remote"]),
                git_call(
                    GitMode::NoHooks,
                    &["fetch", "upstream", "refs/pull/12/head"]
                ),
                git_call(GitMode::Safe, &["rev-parse", "FETCH_HEAD"]),
                git_call(GitMode::Safe, &["rev-parse", "HEAD"]),
                git_call(
                    GitMode::Safe,
                    &["rev-parse", "--symbolic-full-name", "HEAD"]
                ),
            ]
        );
    }

    #[test]
    fn refuses_a_head_that_is_not_on_the_branch() {
        for (symbolic, head) in [("refs/heads/other\n", "other"), ("HEAD\n", "HEAD")] {
            let mut replies = replies("aaa");
            replies[6] = ok(symbolic);
            let runner = StubRunner::new(replies);

            assert_eq!(
                refresh("fix", &runner),
                failed(
                    409,
                    &format!("The worktree has {head} checked out, not fix")
                )
            );
            assert_eq!(runner.calls().len(), 7, "{head}");
        }
    }

    #[test]
    fn refuses_a_fetched_head_that_is_not_the_pr_head() {
        let mut replies = replies("bbb");
        replies[4] = ok("ccc\n");
        let runner = StubRunner::new(replies);

        assert_eq!(
            refresh("fix", &runner),
            failed(
                409,
                "The fetched head ccc is not the head of PR #12, aaa. Try again."
            )
        );
        assert_eq!(
            runner.calls().last(),
            Some(&git_call(GitMode::Safe, &["rev-parse", "FETCH_HEAD"]))
        );
    }

    #[test]
    fn fast_forwards_when_the_head_is_an_ancestor() {
        let runner = StubRunner::new([replies("bbb"), vec![ok(""), ok("")]].concat());

        assert_eq!(refresh("fix", &runner), refreshed(Outcome::FastForward));

        let calls = runner.calls();

        assert_eq!(calls.len(), 9);
        assert_eq!(
            calls[7],
            git_call(
                GitMode::Safe,
                &["merge-base", "--is-ancestor", "bbb", "aaa"]
            )
        );
        assert_eq!(
            calls[8],
            git_call(GitMode::Safe, &["merge", "--ff-only", "aaa"])
        );
    }

    #[test]
    fn resets_when_github_has_the_head() {
        let runner = StubRunner::new(
            [replies("bbb"), vec![err(""), ok("{}"), ok("bbb\n"), ok("")]].concat(),
        );

        assert_eq!(refresh("fix", &runner), refreshed(Outcome::Reset));

        let calls = runner.calls();

        assert_eq!(calls.len(), 11);
        assert_eq!(
            calls[8],
            gh_call(&["api", "repos/{owner}/{repo}/commits/bbb"])
        );
        assert_eq!(calls[9], git_call(GitMode::Safe, &["rev-parse", "HEAD"]));
        assert_eq!(
            calls[10],
            git_call(GitMode::Safe, &["reset", "--keep", "aaa"])
        );
    }

    #[test]
    fn refuses_a_head_that_moved_before_the_reset() {
        let runner =
            StubRunner::new([replies("bbb"), vec![err(""), ok("{}"), ok("ccc\n")]].concat());

        assert_eq!(
            refresh("fix", &runner),
            failed(409, "HEAD moved during the refresh")
        );
        assert_eq!(runner.calls().len(), 10);
    }

    #[test]
    fn refuses_changes_written_before_the_reset() {
        let refused = err("error: Entry 'src/a.rs' not uptodate. Cannot merge.\n\
             fatal: Could not reset index file to revision 'aaa'.");
        let runner = StubRunner::new(
            [
                replies("bbb"),
                vec![err(""), ok("{}"), ok("bbb\n"), refused, ok(" M src/a.rs\n")],
            ]
            .concat(),
        );

        assert_eq!(
            refresh("fix", &runner),
            failed(409, "The worktree has uncommitted changes:\n M src/a.rs")
        );

        let calls = runner.calls();

        assert_eq!(calls.len(), 12);
        assert_eq!(
            calls[11],
            git_call(
                GitMode::Safe,
                &["status", "--porcelain", "--untracked-files=all"]
            )
        );
    }

    #[test]
    fn refuses_commits_github_does_not_have() {
        let missing = err("HTTP 422: No commit found for SHA: bbb");
        let runner = StubRunner::new([replies("bbb"), vec![err(""), missing]].concat());

        assert_eq!(
            refresh("fix", &runner),
            failed(
                409,
                "fix has commits GitHub does not have. A reset would lose them.\n\
                 HTTP 422: No commit found for SHA: bbb"
            )
        );
        assert_eq!(runner.calls().len(), 9);
    }

    #[test]
    fn refuses_uncommitted_changes() {
        let runner = StubRunner::new(vec![ok(" M src/a.rs\n?? b.txt\n")]);

        assert_eq!(
            refresh("fix", &runner),
            failed(
                409,
                "The worktree has uncommitted changes:\n M src/a.rs\n?? b.txt"
            )
        );
        assert_eq!(runner.calls().len(), 1);
    }

    #[test]
    fn refuses_untracked_files() {
        let runner = StubRunner::new(vec![ok("?? b.txt\n")]);

        assert_eq!(
            refresh("fix", &runner),
            failed(409, "The worktree has uncommitted changes:\n?? b.txt")
        );
        assert_eq!(
            runner.calls(),
            [git_call(
                GitMode::Safe,
                &["status", "--porcelain", "--untracked-files=all"]
            )]
        );
    }

    #[test]
    fn refuses_a_pr_that_is_not_open() {
        let merged = pr_json("MERGED", "fix", "alice", false);
        let runner = StubRunner::new(vec![ok(""), ok(&merged)]);

        assert_eq!(refresh("fix", &runner), failed(409, "PR #12 is MERGED"));
        assert_eq!(runner.calls().len(), 2);
    }

    #[test]
    fn refuses_a_branch_that_is_not_the_prs() {
        let same_repo = pr_json("OPEN", "fix", "alice", false);
        let cross_repo = pr_json("OPEN", "fix", "bob", true);

        for (view, branch) in [(&same_repo, "other"), (&cross_repo, "fix")] {
            let runner = StubRunner::new(vec![ok(""), ok(view)]);

            assert_eq!(
                refresh(branch, &runner),
                failed(409, &format!("{branch} is not the branch of PR #12")),
                "{view}"
            );
            assert_eq!(runner.calls().len(), 2, "{view}");
        }

        let runner = StubRunner::new(replies_with(&cross_repo, "aaa", "bob/fix"));

        assert_eq!(refresh("bob/fix", &runner), refreshed(Outcome::Current));
    }

    #[test]
    fn fetches_from_origin_without_upstream() {
        let mut replies = replies("aaa");
        replies[2] = ok("origin\n");
        let runner = StubRunner::new(replies);

        assert_eq!(refresh("fix", &runner), refreshed(Outcome::Current));
        assert_eq!(
            runner.calls()[3],
            git_call(GitMode::NoHooks, &["fetch", "origin", "refs/pull/12/head"])
        );
    }

    #[test]
    fn git_and_gh_failures_are_500() {
        let open = pr_json("OPEN", "fix", "alice", false);
        let rows = [
            (
                vec![err("fatal: not a git repository")],
                "fatal: not a git repository",
                1,
            ),
            (vec![ok(""), err("not logged in")], "not logged in", 2),
            (
                vec![
                    ok(""),
                    ok(&open),
                    ok("origin\n"),
                    err("fatal: couldn't find remote ref"),
                ],
                "fatal: couldn't find remote ref",
                4,
            ),
            (
                [replies("bbb"), vec![ok(""), err("merge failed")]].concat(),
                "merge failed",
                9,
            ),
            (
                [
                    replies("bbb"),
                    vec![err(""), ok("{}"), ok("bbb\n"), err("reset failed"), ok("")],
                ]
                .concat(),
                "reset failed",
                12,
            ),
            (
                [
                    replies("bbb"),
                    vec![
                        err(""),
                        ok("{}"),
                        ok("bbb\n"),
                        err("reset failed"),
                        err("status failed"),
                    ],
                ]
                .concat(),
                "reset failed",
                12,
            ),
        ];

        for (replies, message, calls) in rows {
            let runner = StubRunner::new(replies);

            assert_eq!(refresh("fix", &runner), failed(500, message));
            assert_eq!(runner.calls().len(), calls, "{message}");
        }

        let runner = StubRunner::new(vec![ok(""), ok("not json")]);
        let failure = refresh("fix", &runner).unwrap_err();

        assert_eq!(failure.status, 500);
        assert!(
            failure
                .message
                .starts_with("Cannot parse the gh pr view output: "),
            "{}",
            failure.message
        );
        assert_eq!(runner.calls().len(), 2);
    }

    #[test]
    fn a_second_refresh_waits_for_the_first() {
        let (started, starts) = mpsc::channel();
        let (release, released) = mpsc::channel();
        let runner = GatedRunner {
            stub: StubRunner::new([replies("aaa"), replies("aaa")].concat()),
            started,
            released: Mutex::new(released),
        };

        let (first, second, overlapped) = thread::scope(|scope| {
            let first = scope.spawn(|| refresh("fix", &runner));
            starts
                .recv_timeout(TIMEOUT)
                .expect("the first refresh runs git");

            let second = scope.spawn(|| refresh("fix", &runner));
            let overlapped = starts.recv_timeout(OVERLAP).is_ok();

            drop(release);

            (first.join().unwrap(), second.join().unwrap(), overlapped)
        });

        assert!(!overlapped, "a second refresh ran git while the first ran");
        assert_eq!(first, refreshed(Outcome::Current));
        assert_eq!(second, refreshed(Outcome::Current));
        assert_eq!(runner.stub.calls().len(), 14);
    }

    /// Runs `git args` in `dir`, without the user and system git config.
    fn git(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();

        assert!(status.success(), "git {args:?}");
    }

    /// The canonical main checkout `o/r/main` under `dir` with one commit, and its linked worktree `o/r/feature` on the branch `feature`, or `None` without git.
    fn checkouts(dir: &Path) -> Option<(PathBuf, PathBuf)> {
        if Command::new("git").arg("--version").output().is_err() {
            return None;
        }

        let dir = fs::canonicalize(dir).unwrap();
        let main = dir.join("o/r/main");

        git(&dir, &["init", "-q", "-b", "main", "o/r/main"]);
        git(
            &main,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "init",
            ],
        );
        git(
            &main,
            &["worktree", "add", "-q", "-b", "feature", "../feature"],
        );

        Some((main, dir.join("o/r/feature")))
    }

    /// A `POST` on `/api/worktrees/refresh` for the worktree at `path` and the PR `number`, from the board's host.
    fn request(path: &Path, number: &str) -> Request {
        let path = utf8_percent_encode(&path.to_string_lossy(), NON_ALPHANUMERIC).to_string();

        Request {
            method: "POST".to_string(),
            target: format!("/api/worktrees/refresh?path={path}&number={number}"),
            headers: vec![("Host".to_string(), "127.0.0.1:1".to_string())],
            body: Vec::new(),
        }
    }

    fn text(response: &Response) -> String {
        String::from_utf8(response.body.clone()).unwrap()
    }

    /// The `Content-Type` header of `response`.
    fn content_type(response: &Response) -> Option<&str> {
        response
            .headers
            .iter()
            .find(|(name, _)| name == "Content-Type")
            .map(|(_, value)| value.as_str())
    }

    #[test]
    fn the_route_replies_the_outcome_and_the_head() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let view = pr_json("OPEN", "feature", "alice", false);
        let runner = StubRunner::new(replies_with(&view, "aaa", "feature"));

        let response = post_with(
            &FixedRepos(vec![main]),
            &Watches::load(None),
            &request(&feature, "12"),
            &runner,
        );

        assert_eq!(response.status, 200, "{}", text(&response));
        assert_eq!(
            serde_json::from_slice::<Value>(&response.body).unwrap(),
            json!({ "outcome": "current", "head": "aaa" })
        );
        assert_eq!(runner.calls()[0].0, feature);
    }

    #[test]
    fn a_refresh_clears_the_worktree_notification() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let view = pr_json("OPEN", "feature", "alice", false);
        let runner =
            StubRunner::new([replies_with(&view, "bbb", "feature"), vec![ok(""), ok("")]].concat());

        let worktree = feature.display().to_string();
        let watches = Watches::load(None);
        watches.update(|list| {
            list.push(Watch {
                repo: main.display().to_string(),
                number: PR,
                worktree: worktree.clone(),
                branch: None,
                head: Some("aaa".to_string()),
                dismissed: None,
                ended: false,
                own: false,
                submitted: None,
                acknowledged_head: None,
                comments: None,
                acknowledged_comments: None,
            })
        });
        watches.set_local_head(&worktree, "bbb");

        assert_eq!(watches.notifications().len(), 1);

        let response = post_with(
            &FixedRepos(vec![main]),
            &watches,
            &request(&feature, "12"),
            &runner,
        );

        assert_eq!(response.status, 200, "{}", text(&response));
        assert_eq!(watches.notifications(), vec![]);
    }

    #[test]
    fn a_refresh_keeps_post_review_activity_outstanding() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            return;
        };
        let view = pr_json("OPEN", "feature", "alice", false);
        let runner =
            StubRunner::new([replies_with(&view, "bbb", "feature"), vec![ok(""), ok("")]].concat());
        let worktree = feature.display().to_string();
        let watches = Watches::load(None);
        watches.update(|list| {
            list.push(Watch {
                repo: main.display().to_string(),
                number: PR,
                worktree: worktree.clone(),
                branch: None,
                head: Some("aaa".to_string()),
                dismissed: None,
                ended: false,
                own: false,
                submitted: Some(crate::server::watch::Submission {
                    review: 7,
                    posted: "2026-12-05T18:02:11Z".to_string(),
                    head: Some("bbb".to_string()),
                    comment_ids: None,
                }),
                acknowledged_head: Some("bbb".to_string()),
                comments: None,
                acknowledged_comments: None,
            })
        });
        watches.set_local_head(&worktree, "bbb");
        assert_eq!(watches.notifications().len(), 1);

        let response = post_with(
            &FixedRepos(vec![main]),
            &watches,
            &request(&feature, "12"),
            &runner,
        );

        assert_eq!(response.status, 200, "{}", text(&response));
        assert_eq!(watches.notifications().len(), 1);
        assert_eq!(watches.list()[0].acknowledged_head.as_deref(), Some("bbb"));
        assert_eq!(watches.reviewed().len(), 1);
    }

    #[test]
    fn a_refresh_past_the_last_poll_shows_no_dot() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let view = pr_json("OPEN", "feature", "alice", false);
        let runner =
            StubRunner::new([replies_with(&view, "bbb", "feature"), vec![ok(""), ok("")]].concat());

        let worktree = feature.display().to_string();
        let watches = Watches::load(None);
        watches.update(|list| {
            list.push(Watch {
                repo: main.display().to_string(),
                number: PR,
                worktree: worktree.clone(),
                branch: None,
                head: Some("bbb".to_string()),
                dismissed: None,
                ended: false,
                own: false,
                submitted: None,
                acknowledged_head: None,
                comments: None,
                acknowledged_comments: None,
            })
        });
        watches.set_local_head(&worktree, "bbb");

        assert_eq!(watches.notifications(), vec![]);

        let response = post_with(
            &FixedRepos(vec![main]),
            &watches,
            &request(&feature, "12"),
            &runner,
        );

        assert_eq!(response.status, 200, "{}", text(&response));
        assert_eq!(
            serde_json::from_slice::<Value>(&response.body).unwrap(),
            json!({ "outcome": "fast-forward", "head": "aaa" })
        );
        assert_eq!(watches.notifications(), vec![]);
        assert_eq!(watches.list()[0].head.as_deref(), Some("aaa"));
    }

    #[test]
    fn the_route_replies_a_failure_as_text() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let runner = StubRunner::new(vec![ok(" M a\n")]);

        let response = post_with(
            &FixedRepos(vec![main]),
            &Watches::load(None),
            &request(&feature, "12"),
            &runner,
        );

        assert_eq!(response.status, 409);
        assert_eq!(
            text(&response),
            "The worktree has uncommitted changes:\n M a"
        );
        assert_eq!(content_type(&response), Some("text/plain; charset=utf-8"));
    }

    #[test]
    fn a_foreign_origin_is_403() {
        let runner = StubRunner::new(Vec::new());
        let mut foreign = request(Path::new(WORKTREE), "12");
        foreign
            .headers
            .push(("Origin".to_string(), "https://evil.example".to_string()));

        let response = post_with(
            &FixedRepos(Vec::new()),
            &Watches::load(None),
            &foreign,
            &runner,
        );

        assert_eq!(response.status, 403);
        assert!(runner.calls().is_empty());
    }

    #[test]
    fn bad_input_is_404() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = FixedRepos(vec![main.clone()]);
        let watches = Watches::load(None);
        let runner = StubRunner::new(Vec::new());

        let mut no_path = request(&feature, "12");
        no_path.target = "/api/worktrees/refresh?number=12".to_string();

        let mut other_route = request(&feature, "12");
        other_route.target = other_route.target.replace("refresh", "refresh/x");

        let requests = [
            no_path,
            other_route,
            request(&feature, "0"),
            request(&feature, "x"),
            request(&main, "12"),
            request(&main.parent().unwrap().join("unknown"), "12"),
        ];

        for request in requests {
            let response = post_with(&repos, &watches, &request, &runner);

            assert_eq!(response.status, 404, "{}", request.target);
        }

        assert!(runner.calls().is_empty());
    }

    #[test]
    fn a_worktree_without_a_branch_is_409() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let runner = StubRunner::new(Vec::new());

        git(&feature, &["checkout", "-q", "--detach"]);

        let response = post_with(
            &FixedRepos(vec![main]),
            &Watches::load(None),
            &request(&feature, "12"),
            &runner,
        );

        assert_eq!(response.status, 409);
        assert_eq!(text(&response), "The worktree has no branch");
        assert!(runner.calls().is_empty());
    }
}
