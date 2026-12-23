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

//! Lists the titles and line counts of, finds the PR of, creates and removes the linked worktrees of the configured main checkouts.
//! Routes: `GET /api/worktrees/stats?path=<main checkout>`, `GET /api/worktrees/stats?worktree=<worktree>`,
//! `GET /api/worktrees/pr?path=<worktree>`, `POST /api/worktrees?path=<main checkout>&name=<name>[&issue=<N>][&parent=<worktree>]`
//! and `POST /api/worktrees/remove?path=<worktree>[&force=true]`.

use std::fs;
use std::path::{Path, PathBuf};

use jam_factory_store::git::GitMode;
use serde::Serialize;
use serde_json::json;

use super::api::{json_response, query_field, same_origin, segments};
use super::http::{Request, Response};
use super::issues::view_issue;
use super::notes::{ISSUE_NOTE, write_note};
use super::prs::{Runner, SystemRunner, configured_main, worktree_folder};
use super::repos::{Repo, RepoList, Worktree, list};
use super::stack::{Stack, StackStats, read_stack, stack_stats, stacked_parent, write_stack};

const TEXT: &str = "text/plain; charset=utf-8";

/// The title and the line counts of a linked worktree since it forked from its parent, whether its work is merged, and its stack state.
#[derive(Serialize)]
struct WorktreeStats {
    path: String,
    title: Option<String>,
    additions: Option<u64>,
    deletions: Option<u64>,
    merged: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    stack: Option<StackStats>,
}

/// Answers `GET /api/worktrees/stats` and `GET /api/worktrees/pr` with `repos`.
pub fn get(repos: &dyn RepoList, target: &str) -> Response {
    get_with(repos, target, &SystemRunner { bin: None })
}

/// Answers `GET /api/worktrees/stats` and `GET /api/worktrees/pr` with `repos`, running `git` and `gh` with `runner`.
pub fn get_with(repos: &dyn RepoList, target: &str, runner: &dyn Runner) -> Response {
    match segments(target)[..] {
        ["", "api", "worktrees", "stats"] => stats_reply(repos, target, runner),
        ["", "api", "worktrees", "pr"] => pr_reply(repos, target, runner),
        _ => Response::error(404),
    }
}

/// Answers `GET /api/worktrees/pr?path=<worktree>` with `{"url": ...}`: the PR of its branch in any state, or null when `gh` finds none.
fn pr_reply(repos: &dyn RepoList, target: &str, runner: &dyn Runner) -> Response {
    let linked =
        query_field(target, "path").and_then(|path| linked_worktree(repos, Path::new(&path)));

    let Some((_, worktree)) = linked else {
        return Response::error(404);
    };

    let url = runner
        .run(
            Path::new(&worktree.path),
            "gh",
            &["pr", "view", "--json", "url"],
        )
        .ok()
        .and_then(|json| pr_url(&json));

    json_response(&json!({ "url": url }))
}

/// The `url` field of the `gh pr view --json url` output `json`.
fn pr_url(json: &str) -> Option<String> {
    let reply: serde_json::Value = serde_json::from_str(json).ok()?;

    reply.get("url")?.as_str().map(str::to_string)
}

/// Answers `GET /api/worktrees/stats?worktree=<linked worktree>` with the stats of that worktree,
/// and `GET /api/worktrees/stats?path=<main checkout>` with the stats of its linked worktrees.
fn stats_reply(repos: &dyn RepoList, target: &str, runner: &dyn Runner) -> Response {
    if let Some(path) = query_field(target, "worktree") {
        return worktree_stats_reply(repos, Path::new(&path), runner);
    }

    let Some(main) = configured_main(repos, target) else {
        return Response::error(404);
    };

    json_response(&json!({ "worktrees": all_stats(&main, runner) }))
}

/// Answers `GET /api/worktrees/stats?worktree=<linked worktree>` with the stats of the linked worktree at `path`.
fn worktree_stats_reply(repos: &dyn RepoList, path: &Path, runner: &dyn Runner) -> Response {
    let linked = linked_worktree(repos, path)
        .filter(|(main, worktree)| Path::new(&worktree.path) != Path::new(&main.path));

    let Some((main, worktree)) = linked else {
        return Response::error(404);
    };

    let base = base(&main, runner);

    json_response(&json!(stats(&main, &worktree, base.as_deref(), runner)))
}

/// The stats of each linked worktree of `main`.
fn all_stats(main: &Repo, runner: &dyn Runner) -> Vec<WorktreeStats> {
    let base = base(main, runner);

    main.worktrees
        .iter()
        .map(|worktree| stats(main, worktree, base.as_deref(), runner))
        .collect()
}

/// The branch of the main checkout `main`, or its HEAD sha when its HEAD is detached.
fn base(main: &Repo, runner: &dyn Runner) -> Option<String> {
    match &main.branch {
        Some(branch) => Some(branch.clone()),
        None => runner
            .git(Path::new(&main.path), GitMode::Safe, &["rev-parse", "HEAD"])
            .ok()
            .map(|sha| sha.trim().to_string()),
    }
}

/// The stats of `worktree` of `main` against its fork point from its parent, else from `base`, with no title and no counts when git fails.
fn stats(
    main: &Repo,
    worktree: &Worktree,
    base: Option<&str>,
    runner: &dyn Runner,
) -> WorktreeStats {
    let path = &worktree.path;
    let dir = Path::new(path);

    let fork = stack_fork(main, worktree, runner).or_else(|| {
        runner
            .git(dir, GitMode::Safe, &["merge-base", base?, "HEAD"])
            .ok()
            .map(|sha| sha.trim().to_string())
    });

    let Some(fork) = fork else {
        return WorktreeStats {
            path: path.to_string(),
            title: None,
            additions: None,
            deletions: None,
            merged: false,
            stack: None,
        };
    };

    let range = format!("{fork}..HEAD");
    let title = runner
        .git(
            dir,
            GitMode::Safe,
            &["log", "--reverse", "--format=%s", &range],
        )
        .ok()
        .and_then(|log| first_line(&log));

    let counts = runner
        .git(dir, GitMode::Safe, &["diff", "--numstat", &fork])
        .ok()
        .map(|numstat| line_counts(&numstat));

    WorktreeStats {
        path: path.to_string(),
        title,
        additions: counts.map(|(additions, _)| additions),
        deletions: counts.map(|(_, deletions)| deletions),
        merged: holds_work(main, worktree, runner),
        stack: stack_stats(main, worktree, runner),
    }
}

/// The recorded fork of the child `worktree` of `main` when its history still holds it.
fn stack_fork(main: &Repo, worktree: &Worktree, runner: &dyn Runner) -> Option<String> {
    stacked_parent(main, worktree)?;

    let dir = Path::new(&worktree.path);
    let fork = read_stack(dir)?.fork;

    runner
        .git(
            dir,
            GitMode::Safe,
            &["merge-base", "--is-ancestor", &fork, "HEAD"],
        )
        .is_ok()
        .then_some(fork)
}

/// The first non-empty line of `text`, trimmed.
fn first_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_string)
}

/// The added and deleted lines in the output of `git diff --numstat`. Binary files count zero lines.
fn line_counts(numstat: &str) -> (u64, u64) {
    numstat
        .lines()
        .fold((0, 0), |(additions, deletions), line| {
            let mut fields = line.split('\t');
            let mut count = || fields.next().and_then(|field| field.parse::<u64>().ok());

            let added = count().unwrap_or(0);
            let deleted = count().unwrap_or(0);

            (additions + added, deletions + deleted)
        })
}

/// Answers `POST /api/worktrees` and `POST /api/worktrees/remove` with `repos`.
pub fn post(repos: &dyn RepoList, request: &Request) -> Response {
    post_with(repos, request, &SystemRunner { bin: None })
}

/// Answers `POST /api/worktrees` and `POST /api/worktrees/remove` with `repos`, running `git` with `runner`.
pub fn post_with(repos: &dyn RepoList, request: &Request, runner: &dyn Runner) -> Response {
    if !same_origin(request) {
        return Response::error(403);
    }

    match segments(&request.target)[..] {
        ["", "api", "worktrees"] => add(repos, request, runner),
        ["", "api", "worktrees", "remove"] => remove(repos, request, runner),
        _ => Response::error(404),
    }
}

/// Creates the worktree named by the `name` query field of `request` for the main checkout of its `path` field.
/// With an `issue` field, it writes the note of that issue in the new worktree.
/// With a `parent` field, the new branch starts from the branch of that linked worktree.
fn add(repos: &dyn RepoList, request: &Request, runner: &dyn Runner) -> Response {
    let Some(main) = configured_main(repos, &request.target) else {
        return Response::error(404);
    };

    let name = query_field(&request.target, "name").unwrap_or_default();
    let name = name.trim();

    if name.is_empty() {
        return text_response(400, "The worktree name is empty");
    }

    if name.contains('/') {
        return text_response(400, &format!("The worktree name {name} holds a /"));
    }

    let issue = match issue_number(&request.target) {
        Ok(issue) => issue,
        Err(response) => return response,
    };

    let parent = match parent_branch(&main, &request.target) {
        Ok(parent) => parent,
        Err(response) => return response,
    };

    let user = match repos.github_user() {
        Ok(user) => user,
        Err(error) => return text_response(500, &error),
    };

    let branch = branch_name(user.as_deref(), name);

    let (folder, fork) = match create(&main, &branch, parent.as_deref(), runner) {
        Ok(created) => created,
        Err(response) => return response,
    };

    if let Some(parent) = parent.or_else(|| main.branch.clone()) {
        let stack = Stack {
            parent,
            fork,
            sync_point: None,
        };

        if let Err(error) = write_stack(&folder, &stack) {
            let message = format!(
                "Created {} but could not write its stack file: {error}",
                folder.display()
            );

            return text_response(500, &message);
        }
    }

    let main = Path::new(&main.path);

    if let Some(number) = issue
        && let Err(error) = write_issue_note(main, &folder, number, runner)
    {
        let message = format!(
            "Created {} but could not write its issue note: {error}",
            folder.display()
        );

        return text_response(500, &message);
    }

    json_response(&json!({ "path": folder.to_string_lossy() }))
}

/// The issue in the `issue` query field of `target`, `None` without the field, or a 400 reply unless it is a positive integer.
fn issue_number(target: &str) -> Result<Option<u64>, Response> {
    let Some(issue) = query_field(target, "issue") else {
        return Ok(None);
    };

    match issue.parse::<u64>() {
        Ok(number) if number > 0 => Ok(Some(number)),
        _ => Err(text_response(
            400,
            &format!("{issue} is not an issue number"),
        )),
    }
}

/// The branch of the linked worktree of `main` in the `parent` query field of `target`, or `None` without the field.
/// The reply is a 404 for any other path, and a 409 for a worktree with a detached HEAD.
fn parent_branch(main: &Repo, target: &str) -> Result<Option<String>, Response> {
    let Some(parent) = query_field(target, "parent") else {
        return Ok(None);
    };

    let linked = main
        .worktrees
        .iter()
        .find(|worktree| Path::new(&worktree.path) == Path::new(&parent));

    let Some(worktree) = linked else {
        return Err(Response::error(404));
    };

    match &worktree.branch {
        Some(branch) => Ok(Some(branch.clone())),
        None => Err(text_response(409, &format!("{parent} is not on a branch"))),
    }
}

/// Writes the title and the link of the issue `number` of the main checkout `main` to the issue note of `folder`.
fn write_issue_note(
    main: &Path,
    folder: &Path,
    number: u64,
    runner: &dyn Runner,
) -> Result<(), String> {
    let issue = view_issue(main, number, runner)?;

    write_note(folder, ISSUE_NOTE, &issue.title, &issue.url)
}

/// The branch of the worktree `name`: `{user}/{name}` with a user, else `name`.
pub fn branch_name(user: Option<&str>, name: &str) -> String {
    match user {
        Some(user) => format!("{user}/{name}"),
        None => name.to_string(),
    }
}

/// Creates the branch `branch` in a new sibling worktree of `main`, at the tip of the branch `parent`.
/// Without a parent, it updates the main checkout and starts at its HEAD.
/// It gives the canonical folder of the new worktree and the full sha it starts from.
fn create(
    main: &Repo,
    branch: &str,
    parent: Option<&str>,
    runner: &dyn Runner,
) -> Result<(PathBuf, String), Response> {
    let main = Path::new(&main.path);
    let check = ["check-ref-format", "--branch", branch];

    if runner.git(main, GitMode::Safe, &check).is_err() {
        return Err(text_response(
            400,
            &format!("{branch} is not a valid branch name"),
        ));
    }

    let reference = format!("refs/heads/{branch}");
    let verify = ["rev-parse", "--verify", "--quiet", &reference];

    if runner.git(main, GitMode::Safe, &verify).is_ok() {
        return Err(text_response(
            409,
            &format!("Branch {branch} already exists"),
        ));
    }

    let folder = worktree_folder(main, branch);

    if folder.exists() {
        return Err(text_response(
            409,
            &format!("{} already exists", folder.display()),
        ));
    }

    if parent.is_none()
        && let Err(error) = refresh(main, runner)
    {
        return Err(text_response(
            409,
            &format!("Could not update {}: {error}", main.display()),
        ));
    }

    let start = parent.map_or_else(
        || "HEAD".to_string(),
        |parent| format!("refs/heads/{parent}"),
    );
    let fork = runner
        .git(main, GitMode::Safe, &["rev-parse", "--verify", &start])
        .map_err(|error| text_response(500, &error))?;
    let fork = fork.trim();

    let folder_arg = folder.to_string_lossy();
    let add = ["worktree", "add", "-b", branch, &folder_arg, fork];

    if let Err(error) = runner.git(main, GitMode::NoHooks, &add) {
        return Err(text_response(500, &error));
    }

    let folder = fs::canonicalize(&folder).unwrap_or(folder);

    Ok((folder, fork.to_string()))
}

/// Fast-forwards the checked-out branch of the main checkout `main` to its upstream, when it has one.
fn refresh(main: &Path, runner: &dyn Runner) -> Result<(), String> {
    let upstream = [
        "rev-parse",
        "--abbrev-ref",
        "--symbolic-full-name",
        "@{upstream}",
    ];

    if runner.git(main, GitMode::Safe, &upstream).is_err() {
        return Ok(());
    }

    runner
        .git(main, GitMode::NoHooks, &["pull", "--ff-only"])
        .map(|_| ())
}

/// Removes the linked worktree named by the `path` query field of `request` and deletes its branch.
/// Without `force=true`, it removes nothing when the worktree is not merged into its parent or its main checkout.
fn remove(repos: &dyn RepoList, request: &Request, runner: &dyn Runner) -> Response {
    let Some(path) = query_field(&request.target, "path") else {
        return Response::error(404);
    };

    let Some((main, worktree)) = linked_worktree(repos, Path::new(&path)) else {
        return Response::error(404);
    };

    let force = query_field(&request.target, "force").as_deref() == Some("true");

    if !force && !is_merged(&main, &worktree, runner) {
        return text_response(409, &not_merged(&main, &worktree));
    }

    let dir = Path::new(&main.path);
    let remove = ["worktree", "remove", path.as_str()];

    if let Err(error) = runner.git(dir, GitMode::Safe, &remove) {
        return text_response(409, &error);
    }

    if let Some(branch) = &worktree.branch
        && let Err(error) = runner.git(dir, GitMode::Safe, &["branch", "-D", branch])
    {
        let message =
            format!("Removed the worktree but could not delete the branch {branch}: {error}");

        return text_response(500, &message);
    }

    Response::new(204, TEXT, Vec::new())
}

/// The main checkout of `repos` that lists the linked worktree at `path`, with that worktree.
pub(super) fn linked_worktree(repos: &dyn RepoList, path: &Path) -> Option<(Repo, Worktree)> {
    let paths = repos.paths().ok()?;

    list(&paths).into_iter().find_map(|mut repo| {
        let index = repo
            .worktrees
            .iter()
            .position(|worktree| Path::new(&worktree.path) == path)?;
        let worktree = repo.worktrees.swap_remove(index);

        Some((repo, worktree))
    })
}

/// The commits of `main` that can hold the merged work of `worktree`: the HEAD and the upstream of the main checkout, and its parent.
fn merge_targets(main: &Repo, worktree: &Worktree) -> Vec<String> {
    let parent = stacked_parent(main, worktree).map(|parent| format!("refs/heads/{parent}"));

    ["HEAD", "@{upstream}"]
        .into_iter()
        .map(str::to_string)
        .chain(parent)
        .collect()
}

/// Whether one of the merge targets of `worktree` holds its work, merged or squash-merged.
fn is_merged(main: &Repo, worktree: &Worktree, runner: &dyn Runner) -> bool {
    let Some(tip) = worktree.branch.as_ref().or(worktree.head.as_ref()) else {
        return false;
    };

    let dir = Path::new(&main.path);

    merge_targets(main, worktree)
        .iter()
        .any(|target| holds(dir, target, tip, runner))
}

/// Whether one of the merge targets of `worktree` holds its work, with its tip off the first-parent history of that target.
fn holds_work(main: &Repo, worktree: &Worktree, runner: &dyn Runner) -> bool {
    let Some(tip) = worktree.branch.as_ref().or(worktree.head.as_ref()) else {
        return false;
    };

    let dir = Path::new(&main.path);

    let Ok(sha) = runner.git(dir, GitMode::Safe, &["rev-parse", "--verify", tip]) else {
        return false;
    };
    let sha = sha.trim();

    merge_targets(main, worktree).iter().any(|target| {
        holds(dir, target, tip, runner)
            && runner
                .git(dir, GitMode::Safe, &["rev-list", "--first-parent", target])
                .is_ok_and(|history| !history.lines().any(|line| line == sha))
    })
}

/// Whether `target` holds `tip` in the repository at `dir`, as an ancestor or as a squashed patch.
fn holds(dir: &Path, target: &str, tip: &str, runner: &dyn Runner) -> bool {
    let ancestor = ["merge-base", "--is-ancestor", tip, target];

    if runner.git(dir, GitMode::Safe, &ancestor).is_ok() {
        return true;
    }

    squashed(dir, target, tip, runner).unwrap_or(false)
}

/// Whether `target` holds a commit with the same patch as all of `tip` since their fork point.
/// A `tip` that changes no file is not squashed.
/// The squash commit takes the commit date of `tip`, and repeat calls write the same commit.
fn squashed(dir: &Path, target: &str, tip: &str, runner: &dyn Runner) -> Result<bool, String> {
    let git = |args: &[&str]| runner.git(dir, GitMode::Safe, args);

    let fork = git(&["merge-base", target, tip])?;
    let fork = fork.trim();

    let fork_tree = format!("{fork}^{{tree}}");
    let tip_tree = format!("{tip}^{{tree}}");
    let trees = git(&["rev-parse", &fork_tree, &tip_tree])?;
    let mut trees = trees.lines();

    if trees.next() == trees.next() {
        return Ok(false);
    }

    let date = git(&["log", "-1", "--format=%cd", "--date=raw", tip, "--"])?;
    let date = date.trim();

    let commit_tree = [
        "-c",
        "user.name=Jam Board",
        "-c",
        "user.email=jam-board@localhost",
        "commit-tree",
        "--no-gpg-sign",
        &tip_tree,
        "-p",
        fork,
        "-m",
        "squash",
    ];
    let args = [GitMode::Safe.options().as_slice(), &commit_tree].concat();
    let dates = [("GIT_AUTHOR_DATE", date), ("GIT_COMMITTER_DATE", date)];
    let env = [GitMode::Safe.env(), &dates].concat();

    let squash = runner.run_with(dir, "git", &args, &env)?;

    let cherry = git(&["cherry", target, squash.trim()])?;

    Ok(cherry.starts_with('-'))
}

/// The reply text for the removal of `worktree` when neither its parent nor its main checkout `main` holds its work.
fn not_merged(main: &Repo, worktree: &Worktree) -> String {
    let base = stacked_parent(main, worktree)
        .or(main.branch.as_deref())
        .unwrap_or("the main checkout");

    match &worktree.branch {
        Some(branch) => format!(
            "The branch {branch} is not merged into {base} yet. Jam Board cannot delete it."
        ),
        None => format!(
            "The worktree {} is not merged into {base} yet. Jam Board cannot delete it.",
            worktree.path
        ),
    }
}

/// A plain-text reply with `status` and the body `text`.
fn text_response(status: u16, text: &str) -> Response {
    Response::new(status, TEXT, text.as_bytes().to_vec())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::sync::Mutex;
    use std::thread;
    use std::time::Duration;

    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    use serde_json::Value;

    use super::*;
    use crate::server::repos::{find_main, is_worktree};

    /// The main checkouts `paths` with the GitHub user `user`.
    struct UserRepos {
        paths: Vec<PathBuf>,
        user: Result<Option<String>, String>,
    }

    impl RepoList for UserRepos {
        fn paths(&self) -> Result<Vec<PathBuf>, String> {
            Ok(self.paths.clone())
        }

        fn github_user(&self) -> Result<Option<String>, String> {
            self.user.clone()
        }
    }

    fn repos(main: &Path, user: Option<&str>) -> UserRepos {
        UserRepos {
            paths: vec![main.to_path_buf()],
            user: Ok(user.map(str::to_string)),
        }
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

    /// The canonical main checkout `o/r/main` under `dir` with one commit, or `None` without git.
    fn main_checkout(dir: &Path) -> Option<PathBuf> {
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

        Some(main)
    }

    /// A `POST` on `/api/worktrees` for the main checkout `main` and the worktree `name`, from the board's host.
    fn request(main: &Path, name: &str) -> Request {
        let encode = |text: &str| utf8_percent_encode(text, NON_ALPHANUMERIC).to_string();
        let target = format!(
            "/api/worktrees?path={}&name={}",
            encode(&main.to_string_lossy()),
            encode(name)
        );

        Request {
            method: "POST".to_string(),
            target,
            headers: vec![("Host".to_string(), "127.0.0.1:1".to_string())],
            body: Vec::new(),
        }
    }

    fn text(response: &Response) -> String {
        String::from_utf8(response.body.clone()).unwrap()
    }

    /// The branch of the linked worktree at `path` of the main checkout `main`.
    fn branch_of(repos: &UserRepos, main: &Path, path: &Path) -> Option<String> {
        find_main(repos, main)?
            .worktrees
            .into_iter()
            .find(|worktree| Path::new(&worktree.path) == path)?
            .branch
    }

    #[test]
    fn branch_names_take_the_user_prefix() {
        assert_eq!(branch_name(Some("octonato"), "fix"), "octonato/fix");
        assert_eq!(branch_name(None, "fix"), "fix");
    }

    #[test]
    fn creates_a_prefixed_branch_in_a_sibling_folder() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, Some("octonato"));

        let response = post(&repos, &request(&main, " fix-it "));

        assert_eq!(response.status, 200, "{}", text(&response));

        let reply: Value = serde_json::from_slice(&response.body).unwrap();
        let folder = main.parent().unwrap().join("fix-it");

        assert_eq!(reply["path"], folder.to_string_lossy().as_ref());
        assert!(is_worktree(&repos, &folder));
        assert_eq!(
            branch_of(&repos, &main, &folder).as_deref(),
            Some("octonato/fix-it")
        );
    }

    #[test]
    fn creates_a_bare_branch_without_a_user() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, None);

        let response = post(&repos, &request(&main, "fix-it"));

        assert_eq!(response.status, 200, "{}", text(&response));

        let folder = main.parent().unwrap().join("fix-it");

        assert_eq!(branch_of(&repos, &main, &folder).as_deref(), Some("fix-it"));
    }

    /// Commits an empty commit with the message `message` in `dir`.
    fn commit(dir: &Path, message: &str) {
        git(
            dir,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                message,
            ],
        );
    }

    /// The full sha of `revision` in `dir`.
    fn sha(dir: &Path, revision: &str) -> String {
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["rev-parse", revision])
            .output()
            .unwrap();

        String::from_utf8(output.stdout).unwrap().trim().to_string()
    }

    /// Makes `main` track the bare remote `remote.git` next to it, and returns a clone that pushes to that remote.
    fn track_remote(main: &Path) -> PathBuf {
        let dir = main.parent().unwrap().parent().unwrap();
        let remote = dir.join("remote.git");
        let pusher = dir.join("pusher");

        git(
            dir,
            &[
                "clone",
                "-q",
                "--bare",
                &main.to_string_lossy(),
                "remote.git",
            ],
        );
        git(
            main,
            &["remote", "add", "origin", &remote.to_string_lossy()],
        );
        git(main, &["fetch", "-q", "origin"]);
        git(main, &["branch", "-q", "-u", "origin/main"]);
        git(dir, &["clone", "-q", &remote.to_string_lossy(), "pusher"]);

        pusher
    }

    #[test]
    fn starts_the_worktree_at_the_remote_head() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let pusher = track_remote(&main);

        commit(&pusher, "remote work");
        git(&pusher, &["push", "-q", "origin", "main"]);

        let response = post(&repos(&main, None), &request(&main, "fix"));

        assert_eq!(response.status, 200, "{}", text(&response));

        let folder = main.parent().unwrap().join("fix");
        let remote_head = sha(&pusher, "HEAD");

        assert_eq!(sha(&main, "HEAD"), remote_head);
        assert_eq!(sha(&folder, "HEAD"), remote_head);
    }

    /// A `POST` on `/api/worktrees` for the main checkout `main`, the worktree `name` and the parent worktree `parent`.
    fn child_request(main: &Path, name: &str, parent: &Path) -> Request {
        let parent = utf8_percent_encode(&parent.to_string_lossy(), NON_ALPHANUMERIC).to_string();
        let mut request = request(main, name);
        request.target = format!("{}&parent={parent}", request.target);

        request
    }

    /// The stack file of the worktree `folder`.
    fn stack_of(folder: &Path) -> Stack {
        let json = fs::read_to_string(folder.join(".jam-factory/stack.json")).unwrap();

        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn a_worktree_from_main_has_main_as_its_parent() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };

        let response = post(&repos(&main, None), &request(&main, "fix"));

        assert_eq!(response.status, 200, "{}", text(&response));
        assert_eq!(
            stack_of(&main.parent().unwrap().join("fix")),
            Stack {
                parent: "main".to_string(),
                fork: sha(&main, "HEAD"),
                sync_point: None,
            }
        );
    }

    #[test]
    fn a_child_worktree_starts_at_the_branch_of_its_parent() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, Some("octonato"));
        let parent = main.parent().unwrap().join("feature-1.a");

        let response = post(&repos, &request(&main, "feature-1.a"));
        assert_eq!(response.status, 200, "{}", text(&response));

        commit(&parent, "parent work");
        commit(&main, "later main work");

        let response = post(&repos, &child_request(&main, "feature-1.b", &parent));
        assert_eq!(response.status, 200, "{}", text(&response));

        let child = main.parent().unwrap().join("feature-1.b");
        let fork = sha(&parent, "HEAD");

        assert_eq!(sha(&child, "HEAD"), fork);
        assert_eq!(
            branch_of(&repos, &main, &child).as_deref(),
            Some("octonato/feature-1.b")
        );
        assert_eq!(
            stack_of(&child),
            Stack {
                parent: "octonato/feature-1.a".to_string(),
                fork,
                sync_point: None,
            }
        );
    }

    #[test]
    fn refuses_a_parent_that_is_not_a_linked_worktree_on_a_branch() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, None);
        let detached = add_worktree(&main, "detached");
        git(&detached, &["checkout", "-q", "--detach"]);

        for (parent, status) in [(main.join("missing"), 404), (detached, 409)] {
            let response = post(&repos, &child_request(&main, "child", &parent));

            assert_eq!(response.status, status, "{}", text(&response));
        }

        assert!(!main.parent().unwrap().join("child").exists());
        assert!(!has_branch(&main, "child"));
    }

    #[test]
    fn refuses_when_main_cannot_fast_forward() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let pusher = track_remote(&main);

        commit(&pusher, "remote work");
        git(&pusher, &["push", "-q", "origin", "main"]);
        commit(&main, "local work");

        let response = post(&repos(&main, None), &request(&main, "fix"));

        assert_eq!(response.status, 409, "{}", text(&response));
        assert!(
            text(&response).starts_with("Could not update"),
            "{}",
            text(&response)
        );
        assert!(!main.parent().unwrap().join("fix").exists());
        assert!(!has_branch(&main, "fix"));
    }

    #[test]
    fn refuses_bad_names_and_taken_branches_or_folders() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, Some("octonato"));

        git(&main, &["branch", "octonato/taken"]);
        fs::create_dir(main.parent().unwrap().join("busy")).unwrap();

        for (name, status) in [
            ("", 400),
            ("  ", 400),
            ("a/b", 400),
            ("bad..name", 400),
            ("taken", 409),
            ("busy", 409),
        ] {
            let response = post(&repos, &request(&main, name));

            assert_eq!(response.status, status, "{name:?}: {}", text(&response));
        }
    }

    #[test]
    fn checks_origin_route_checkout_and_config() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };

        let mut foreign = request(&main, "x");
        foreign
            .headers
            .push(("Origin".to_string(), "http://evil".to_string()));
        assert_eq!(post(&repos(&main, None), &foreign).status, 403);

        let mut other_route = request(&main, "x");
        other_route.target = other_route.target.replace("worktrees", "worktrees/x");
        assert_eq!(post(&repos(&main, None), &other_route).status, 404);

        let unlisted = repos(&main.parent().unwrap().join("other"), None);
        assert_eq!(post(&unlisted, &request(&main, "x")).status, 404);

        let broken = UserRepos {
            paths: vec![main.clone()],
            user: Err("bad config".to_string()),
        };
        let response = post(&broken, &request(&main, "x"));
        assert_eq!(response.status, 500);
        assert_eq!(text(&response), "bad config");
    }

    /// The `gh issue view` output of the issue `45` of `o/r`.
    const ISSUE: &str = r#"{"number":45,"title":"Add X","url":"https://github.com/o/r/issues/45"}"#;

    /// A gh call: the folder and the arguments.
    type GhCall = (PathBuf, Vec<String>);

    /// A runner that runs `git` for real and answers each `gh` call with `gh`.
    struct GhStub {
        gh: Result<String, String>,
        calls: Mutex<Vec<GhCall>>,
    }

    impl GhStub {
        fn new(gh: Result<&str, &str>) -> GhStub {
            GhStub {
                gh: gh.map(str::to_string).map_err(str::to_string),
                calls: Mutex::new(Vec::new()),
            }
        }

        fn gh_calls(&self) -> Vec<GhCall> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl Runner for GhStub {
        fn run_with(
            &self,
            dir: &Path,
            program: &str,
            args: &[&str],
            env: &[(&str, &str)],
        ) -> Result<String, String> {
            if program != "gh" {
                return SystemRunner { bin: None }.run_with(dir, program, args, env);
            }

            let args = args.iter().map(|arg| arg.to_string()).collect();
            self.calls.lock().unwrap().push((dir.to_path_buf(), args));

            self.gh.clone()
        }
    }

    /// A `POST` on `/api/worktrees` for the main checkout `main`, the worktree `name` and the `issue` field `issue`.
    fn issue_request(main: &Path, name: &str, issue: &str) -> Request {
        let mut request = request(main, name);
        request.target = format!("{}&issue={issue}", request.target);

        request
    }

    #[test]
    fn an_issue_worktree_holds_the_issue_note() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let runner = GhStub::new(Ok(ISSUE));

        let response = post_with(
            &repos(&main, None),
            &issue_request(&main, "add_x_45", "45"),
            &runner,
        );

        assert_eq!(response.status, 200, "{}", text(&response));

        let reply: Value = serde_json::from_slice(&response.body).unwrap();
        let folder = main.parent().unwrap().join("add_x_45");

        assert_eq!(reply["path"], folder.to_string_lossy().as_ref());
        assert_eq!(
            fs::read_to_string(folder.join(".jam-factory/issue.md")).unwrap(),
            "# Add X\n\nhttps://github.com/o/r/issues/45\n"
        );

        let view = ["issue", "view", "45", "--json", "number,title,url"].map(String::from);
        assert_eq!(runner.gh_calls(), [(main, view.to_vec())]);
    }

    #[test]
    fn a_worktree_without_issue_writes_no_note() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let runner = GhStub::new(Ok(ISSUE));

        let response = post_with(&repos(&main, None), &request(&main, "fix"), &runner);

        assert_eq!(response.status, 200, "{}", text(&response));
        assert!(
            !main
                .parent()
                .unwrap()
                .join("fix/.jam-factory/issue.md")
                .exists()
        );
        assert!(runner.gh_calls().is_empty());
    }

    #[test]
    fn a_bad_issue_number_is_400_before_any_worktree() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let runner = GhStub::new(Ok(ISSUE));

        for issue in ["0", "abc"] {
            let response = post_with(
                &repos(&main, None),
                &issue_request(&main, "fix", issue),
                &runner,
            );

            assert_eq!(response.status, 400, "{issue}: {}", text(&response));
        }

        assert!(!main.parent().unwrap().join("fix").exists());
        assert!(!has_branch(&main, "fix"));
        assert!(runner.gh_calls().is_empty());
    }

    #[test]
    fn a_failed_issue_view_keeps_the_worktree() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let runner = GhStub::new(Err("boom"));

        let response = post_with(
            &repos(&main, None),
            &issue_request(&main, "fix", "45"),
            &runner,
        );

        let folder = main.parent().unwrap().join("fix");
        let body = text(&response);

        assert_eq!(response.status, 500, "{body}");
        assert!(body.contains(folder.to_string_lossy().as_ref()), "{body}");
        assert!(body.contains("boom"), "{body}");
        assert!(is_worktree(&repos(&main, None), &folder));
    }

    /// A `POST` on `/api/worktrees/remove` for the worktree at `path`, from the board's host.
    fn remove_request(path: &Path) -> Request {
        let path = utf8_percent_encode(&path.to_string_lossy(), NON_ALPHANUMERIC).to_string();

        Request {
            method: "POST".to_string(),
            target: format!("/api/worktrees/remove?path={path}"),
            headers: vec![("Host".to_string(), "127.0.0.1:1".to_string())],
            body: Vec::new(),
        }
    }

    /// A forced `POST` on `/api/worktrees/remove` for the worktree at `path`, from the board's host.
    fn force_remove_request(path: &Path) -> Request {
        let mut request = remove_request(path);
        request.target.push_str("&force=true");

        request
    }

    /// Adds the linked worktree `name` on the new branch `name` next to `main`, and returns its folder.
    fn add_worktree(main: &Path, name: &str) -> PathBuf {
        let folder = main.parent().unwrap().join(name);

        git(
            main,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                name,
                &folder.to_string_lossy(),
            ],
        );

        folder
    }

    /// Writes `text` to `file` in `dir` and commits it with the message `message`.
    fn commit_file(dir: &Path, file: &str, text: &str, message: &str) {
        fs::write(dir.join(file), text).unwrap();
        git(dir, &["add", file]);
        commit(dir, message);
    }

    /// The `/api/worktrees/stats` reply for the main checkout `main` of `repos`.
    fn stats_reply(repos: &UserRepos, main: &Path) -> Response {
        let path = utf8_percent_encode(&main.to_string_lossy(), NON_ALPHANUMERIC).to_string();

        get(repos, &format!("/api/worktrees/stats?path={path}"))
    }

    /// The `merged` field of the stats entry of `folder` in the stats of the main checkout `main` of `repos`.
    fn merged_stat(repos: &UserRepos, main: &Path, folder: &Path) -> Value {
        let response = stats_reply(repos, main);

        assert_eq!(response.status, 200, "{}", text(&response));

        let reply: Value = serde_json::from_slice(&response.body).unwrap();

        reply["worktrees"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["path"] == folder.to_string_lossy().as_ref())
            .map(|entry| entry["merged"].clone())
            .unwrap()
    }

    #[test]
    fn line_counts_sum_the_numstat_and_skip_binary_files() {
        assert_eq!(line_counts(""), (0, 0));
        assert_eq!(
            line_counts("3\t1\ta.txt\n-\t-\timage.png\n2\t0\tb.txt\n"),
            (5, 1)
        );
    }

    #[test]
    fn stats_give_the_first_commit_and_the_lines_since_the_fork_point() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, None);

        commit_file(&main, "a.txt", "one\ntwo\n", "base");
        let fix = add_worktree(&main, "fix");
        let empty = add_worktree(&main, "empty");

        commit_file(&fix, "a.txt", "one\n2\nthree\n", "feat: first");
        commit(&fix, "second");
        fs::write(fix.join("a.txt"), "one\n2\nthree\nfour\n").unwrap();
        commit(&main, "later main work");

        let response = stats_reply(&repos, &main);

        assert_eq!(response.status, 200, "{}", text(&response));

        let reply: Value = serde_json::from_slice(&response.body).unwrap();
        let of = |folder: &Path| {
            reply["worktrees"]
                .as_array()
                .unwrap()
                .iter()
                .find(|entry| entry["path"] == folder.to_string_lossy().as_ref())
                .cloned()
                .unwrap()
        };

        assert_eq!(reply["worktrees"].as_array().unwrap().len(), 2);
        assert_eq!(
            of(&fix),
            json!({ "path": fix, "title": "feat: first", "additions": 3, "deletions": 1, "merged": false })
        );
        assert_eq!(
            of(&empty),
            json!({ "path": empty, "title": null, "additions": 0, "deletions": 0, "merged": false })
        );
    }

    /// The main checkout with the worktree `a` and its child `b`, each with one commit.
    struct Stacked {
        _dir: tempfile::TempDir,
        repos: UserRepos,
        main: PathBuf,
        a: PathBuf,
        b: PathBuf,
    }

    impl Stacked {
        /// `None` without git.
        fn new() -> Option<Stacked> {
            let dir = tempfile::tempdir().unwrap();
            let main = main_checkout(dir.path())?;

            let a = add_worktree(&main, "a");
            let init = sha(&main, "HEAD");
            commit_file(&a, "a.txt", "1\n2\n", "a1");
            record(&a, "main", &init, None);

            let b = main.parent().unwrap().join("b");
            git(&a, &["worktree", "add", "-q", "-b", "b", "../b"]);
            commit_file(&b, "b.txt", "1\n", "b1");
            record(&b, "a", &sha(&a, "HEAD"), None);

            Some(Stacked {
                _dir: dir,
                repos: repos(&main, None),
                main,
                a,
                b,
            })
        }

        /// The stats of the worktree at `path`.
        fn stats(&self, path: &Path) -> Value {
            let response = worktree_stats_reply(&self.repos, path);

            assert_eq!(response.status, 200, "{}", text(&response));

            serde_json::from_slice(&response.body).unwrap()
        }

        /// The stack states of `a` and `b`, each with its number of commits.
        fn states(&self) -> [(String, u64); 2] {
            [&self.a, &self.b].map(|path| {
                let stack = &self.stats(path)["stack"];

                (
                    stack["state"].as_str().unwrap().to_string(),
                    stack["commits"].as_u64().unwrap(),
                )
            })
        }

        /// Sets the sync point of `a` to its HEAD.
        fn sync(&self) {
            let fork = read_stack(&self.a).unwrap().fork;

            record(&self.a, "main", &fork, Some(sha(&self.a, "HEAD")));
        }
    }

    fn record(folder: &Path, parent: &str, fork: &str, sync_point: Option<String>) {
        let stack = Stack {
            parent: parent.to_string(),
            fork: fork.to_string(),
            sync_point,
        };

        write_stack(folder, &stack).unwrap();
    }

    fn state(name: &str, commits: u64) -> (String, u64) {
        (name.to_string(), commits)
    }

    #[test]
    fn stats_count_the_lines_of_a_child_from_its_fork() {
        let Some(stacked) = Stacked::new() else {
            eprintln!("skipped: git is missing");
            return;
        };

        let stats = stacked.stats(&stacked.b);

        assert_eq!(stats["title"], "b1");
        assert_eq!(stats["additions"], 1);
        assert_eq!(stacked.stats(&stacked.a)["additions"], 2);
    }

    #[test]
    fn stack_states_follow_the_sync_point() {
        let Some(stacked) = Stacked::new() else {
            eprintln!("skipped: git is missing");
            return;
        };

        assert_eq!(stacked.states(), [state("in-step", 0), state("in-step", 0)]);

        commit(&stacked.a, "a2");
        commit(&stacked.a, "a3");
        assert_eq!(stacked.states(), [state("ahead", 2), state("in-step", 0)]);

        stacked.sync();
        assert_eq!(stacked.states(), [state("in-step", 0), state("rebase", 2)]);

        commit(&stacked.a, "a4");
        assert_eq!(stacked.states(), [state("ahead", 1), state("rebase", 2)]);

        record(&stacked.b, "a", &sha(&stacked.a, "HEAD"), None);
        assert_eq!(stacked.states(), [state("ahead", 1), state("in-step", 0)]);

        git(&stacked.a, &["reset", "-q", "--hard", "HEAD~2"]);
        assert_eq!(stacked.states(), [state("rewritten", 0), state("waits", 0)]);
    }

    #[test]
    fn only_a_worktree_with_a_parent_or_a_child_has_a_stack_state() {
        let Some(stacked) = Stacked::new() else {
            eprintln!("skipped: git is missing");
            return;
        };
        let alone = add_worktree(&stacked.main, "alone");
        record(&alone, "main", &sha(&stacked.main, "HEAD"), None);

        assert_eq!(stacked.stats(&alone).get("stack"), None);
    }

    #[test]
    fn a_child_of_a_deleted_parent_must_rebase() {
        let Some(stacked) = Stacked::new() else {
            eprintln!("skipped: git is missing");
            return;
        };

        git(
            &stacked.main,
            &[
                "worktree",
                "remove",
                "--force",
                &stacked.a.to_string_lossy(),
            ],
        );
        git(&stacked.main, &["branch", "-q", "-D", "a"]);

        assert_eq!(
            stacked.stats(&stacked.b)["stack"],
            json!({ "state": "rebase", "commits": 0 })
        );
    }

    #[test]
    fn a_child_squash_merged_into_its_parent_is_merged_and_removable() {
        let Some(stacked) = Stacked::new() else {
            eprintln!("skipped: git is missing");
            return;
        };

        assert_eq!(stacked.stats(&stacked.b)["merged"], false);

        let refused = post(&stacked.repos, &remove_request(&stacked.b));
        assert_eq!(refused.status, 409);
        assert_eq!(
            text(&refused),
            "The branch b is not merged into a yet. Jam Board cannot delete it."
        );

        squash_merge(&stacked.a, "b");

        assert_eq!(stacked.stats(&stacked.b)["merged"], true);
        assert_eq!(stacked.stats(&stacked.a)["merged"], false);

        let removed = post(&stacked.repos, &remove_request(&stacked.b));
        assert_eq!(removed.status, 204, "{}", text(&removed));
    }

    #[test]
    fn the_repos_reply_names_the_parent_of_each_worktree() {
        let Some(stacked) = Stacked::new() else {
            eprintln!("skipped: git is missing");
            return;
        };

        let main = find_main(&stacked.repos, &stacked.main).unwrap();
        let parents: Vec<Option<&str>> = main
            .worktrees
            .iter()
            .map(|worktree| worktree.parent.as_deref())
            .collect();

        assert_eq!(parents, [Some("main"), Some("a")]);
    }

    #[test]
    fn stats_merged_is_false_for_a_fresh_worktree() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, None);
        let fresh = add_worktree(&main, "fresh");

        commit(&main, "later main work");

        assert_eq!(merged_stat(&repos, &main, &fresh), json!(false));
    }

    #[test]
    fn stats_merged_is_true_for_a_squash_merged_branch() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, None);
        let fix = add_worktree(&main, "fix");

        commit_file(&fix, "a.txt", "work\n", "work");
        squash_merge(&main, "fix");

        assert_eq!(merged_stat(&repos, &main, &fix), json!(true));
    }

    #[test]
    fn stats_merged_is_true_for_a_branch_merged_with_a_merge_commit() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, None);
        let fix = add_worktree(&main, "fix");

        commit_file(&fix, "a.txt", "work\n", "work");
        commit(&main, "main work");
        git(
            &main,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "merge",
                "-q",
                "--no-ff",
                "-m",
                "merge fix",
                "fix",
            ],
        );

        assert_eq!(merged_stat(&repos, &main, &fix), json!(true));
    }

    #[test]
    fn stats_merged_is_false_for_an_unmerged_branch() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, None);
        let fix = add_worktree(&main, "fix");

        commit_file(&fix, "a.txt", "work\n", "work");

        assert_eq!(merged_stat(&repos, &main, &fix), json!(false));
    }

    #[test]
    fn stats_merged_is_false_for_a_fresh_worktree_when_the_upstream_is_ahead() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, None);
        let pusher = track_remote(&main);
        let fresh = add_worktree(&main, "fresh");

        commit(&pusher, "remote work");
        git(&pusher, &["push", "-q", "origin", "main"]);
        git(&main, &["fetch", "-q", "origin"]);

        assert_eq!(merged_stat(&repos, &main, &fresh), json!(false));
    }

    #[test]
    fn stats_merged_is_true_for_a_branch_squash_merged_into_the_upstream_only() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, None);
        let pusher = track_remote(&main);
        let fix = add_worktree(&main, "fix");

        commit_file(&fix, "a.txt", "work\n", "work");
        git(&fix, &["push", "-q", "origin", "fix"]);

        git(&pusher, &["fetch", "-q", "origin"]);
        squash_merge(&pusher, "origin/fix");
        git(&pusher, &["push", "-q", "origin", "main"]);

        git(&main, &["fetch", "-q", "origin"]);

        assert_eq!(merged_stat(&repos, &main, &fix), json!(true));
    }

    /// The count of loose objects in the repository at `dir`.
    fn loose_objects(dir: &Path) -> u64 {
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .arg("count-objects")
            .output()
            .unwrap();

        String::from_utf8(output.stdout)
            .unwrap()
            .split_whitespace()
            .next()
            .and_then(|count| count.parse().ok())
            .unwrap()
    }

    #[test]
    fn stats_write_no_new_object_on_a_later_read() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, None);
        let fix = add_worktree(&main, "fix");

        commit_file(&fix, "a.txt", "work\n", "work");

        assert_eq!(merged_stat(&repos, &main, &fix), json!(false));
        let before = loose_objects(&main);

        thread::sleep(Duration::from_millis(1100));

        assert_eq!(merged_stat(&repos, &main, &fix), json!(false));
        assert_eq!(loose_objects(&main), before);
    }

    #[test]
    fn stats_answer_only_their_route_for_a_configured_main_checkout() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let linked = add_worktree(&main, "fix");

        assert_eq!(stats_reply(&repos(&main, None), &linked).status, 404);
        assert_eq!(get(&repos(&main, None), "/api/worktrees/stats").status, 404);
        assert_eq!(get(&repos(&main, None), "/api/worktrees/other").status, 404);
    }

    /// The `/api/worktrees/stats` reply for the linked worktree at `path` of `repos`.
    fn worktree_stats_reply(repos: &UserRepos, path: &Path) -> Response {
        let path = utf8_percent_encode(&path.to_string_lossy(), NON_ALPHANUMERIC).to_string();

        get(repos, &format!("/api/worktrees/stats?worktree={path}"))
    }

    #[test]
    fn stats_of_one_worktree_match_its_entry_in_the_repo_stats() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, None);

        commit_file(&main, "a.txt", "one\ntwo\n", "base");
        let fix = add_worktree(&main, "fix");
        add_worktree(&main, "other");

        commit_file(&fix, "a.txt", "one\n2\nthree\n", "feat: first");
        commit(&main, "later main work");

        let response = worktree_stats_reply(&repos, &fix);

        assert_eq!(response.status, 200, "{}", text(&response));

        let reply: Value = serde_json::from_slice(&response.body).unwrap();
        let all: Value = serde_json::from_slice(&stats_reply(&repos, &main).body).unwrap();
        let entry = all["worktrees"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["path"] == fix.to_string_lossy().as_ref())
            .cloned()
            .unwrap();

        assert_eq!(reply, entry);
        assert_eq!(reply["title"], "feat: first");
    }

    #[test]
    fn stats_of_an_unknown_worktree_are_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, None);

        add_worktree(&main, "fix");

        let nowhere = worktree_stats_reply(&repos, Path::new("/nowhere"));
        assert_eq!(nowhere.status, 404, "{}", text(&nowhere));

        let checkout = worktree_stats_reply(&repos, &main);
        assert_eq!(checkout.status, 404, "{}", text(&checkout));
    }

    /// The `/api/worktrees/pr` reply for the worktree at `path` of `repos`, running `gh` with `runner`.
    fn pr_reply(repos: &UserRepos, path: &Path, runner: &GhStub) -> Response {
        let path = utf8_percent_encode(&path.to_string_lossy(), NON_ALPHANUMERIC).to_string();

        get_with(repos, &format!("/api/worktrees/pr?path={path}"), runner)
    }

    #[test]
    fn the_pr_of_a_worktree_is_the_gh_pr_view_url_of_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let fix = add_worktree(&main, "fix");
        let runner = GhStub::new(Ok(r#"{"url":"https://github.com/o/r/pull/7"}"#));

        let response = pr_reply(&repos(&main, None), &fix, &runner);

        assert_eq!(response.status, 200, "{}", text(&response));

        let reply: Value = serde_json::from_slice(&response.body).unwrap();
        assert_eq!(reply, json!({ "url": "https://github.com/o/r/pull/7" }));

        let view = ["pr", "view", "--json", "url"].map(str::to_string).to_vec();
        assert_eq!(runner.gh_calls(), [(fix, view)]);
    }

    #[test]
    fn the_pr_of_a_worktree_is_null_when_gh_fails_or_gives_no_url() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let fix = add_worktree(&main, "fix");

        for gh in [Err("no pull requests found for branch \"fix\""), Ok("{}")] {
            let response = pr_reply(&repos(&main, None), &fix, &GhStub::new(gh));

            assert_eq!(response.status, 200, "{}", text(&response));

            let reply: Value = serde_json::from_slice(&response.body).unwrap();
            assert_eq!(reply, json!({ "url": null }), "{gh:?}");
        }
    }

    #[test]
    fn the_pr_of_an_unknown_worktree_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, None);
        let runner = GhStub::new(Ok(r#"{"url":"https://github.com/o/r/pull/7"}"#));

        let nowhere = pr_reply(&repos, Path::new("/nowhere"), &runner);
        assert_eq!(nowhere.status, 404, "{}", text(&nowhere));

        let missing = get_with(&repos, "/api/worktrees/pr", &runner);
        assert_eq!(missing.status, 404, "{}", text(&missing));

        assert!(runner.gh_calls().is_empty());
    }

    /// Writes a script in `dir` that creates `dir/marker`, and returns the script and the marker.
    fn marker_script(dir: &Path) -> (PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt;

        let script = dir.join("marker.sh");
        let marker = dir.join("marker");

        fs::write(
            &script,
            format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();

        (script, marker)
    }

    #[test]
    fn stats_run_no_fsmonitor_of_the_repo() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, None);
        let (script, marker) = marker_script(dir.path());

        commit_file(&main, "a.txt", "one\n", "base");
        let fix = add_worktree(&main, "fix");
        fs::write(fix.join("a.txt"), "two\n").unwrap();
        git(
            &main,
            &["config", "core.fsmonitor", &script.to_string_lossy()],
        );

        git(&fix, &["status", "--porcelain"]);
        assert!(marker.exists(), "plain git runs the fsmonitor");
        fs::remove_file(&marker).unwrap();

        let response = stats_reply(&repos, &main);
        let reply: Value = serde_json::from_slice(&response.body).unwrap();

        assert_eq!(reply["worktrees"][0]["additions"], 1, "{reply}");
        assert!(!marker.exists());
    }

    #[test]
    fn creating_a_worktree_runs_no_hook_of_the_repo() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let (script, marker) = marker_script(dir.path());

        let hooks = main.join(".git/hooks");
        fs::create_dir_all(&hooks).unwrap();
        fs::copy(&script, hooks.join("post-checkout")).unwrap();

        add_worktree(&main, "plain");
        assert!(marker.exists(), "plain git runs the hook");
        fs::remove_file(&marker).unwrap();

        let response = post(&repos(&main, None), &request(&main, "fix"));

        assert_eq!(response.status, 200, "{}", text(&response));
        assert!(main.parent().unwrap().join("fix").exists());
        assert!(!marker.exists());
    }

    /// Squash-merges the branch `branch` into the checked-out branch of `dir` and commits it.
    fn squash_merge(dir: &Path, branch: &str) {
        git(dir, &["merge", "-q", "--squash", branch]);
        commit(dir, &format!("squashed {branch}"));
    }

    /// Whether the main checkout `main` holds the branch `branch`.
    fn has_branch(main: &Path, branch: &str) -> bool {
        Command::new("git")
            .arg("-C")
            .arg(main)
            .args([
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/heads/{branch}"),
            ])
            .stdout(Stdio::null())
            .status()
            .unwrap()
            .success()
    }

    #[test]
    fn removes_a_worktree_with_its_merged_branch() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, None);
        let folder = add_worktree(&main, "fix");
        let other = add_worktree(&main, "other");

        let response = post(&repos, &remove_request(&folder));

        assert_eq!(response.status, 204, "{}", text(&response));
        assert!(!folder.exists());
        assert!(!has_branch(&main, "fix"));
        assert!(other.exists());
        assert!(has_branch(&main, "other"));
    }

    /// Asserts that removing the worktree `folder` of `main` on the branch `fix` is refused and keeps both.
    fn assert_refused_as_unmerged(main: &Path, folder: &Path) {
        let repos = repos(main, None);

        let response = post(&repos, &remove_request(folder));

        assert_eq!(response.status, 409, "{}", text(&response));
        assert_eq!(
            text(&response),
            "The branch fix is not merged into main yet. Jam Board cannot delete it."
        );
        assert!(folder.exists());
        assert!(has_branch(main, "fix"));
    }

    #[test]
    fn keeps_an_unmerged_worktree_and_its_branch() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let folder = add_worktree(&main, "fix");

        commit_file(&folder, "a.txt", "work\n", "work");

        assert_refused_as_unmerged(&main, &folder);
    }

    #[test]
    fn keeps_a_branch_of_empty_commits() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let folder = add_worktree(&main, "fix");

        commit(&folder, "work");
        commit(&main, "later main work");

        assert_refused_as_unmerged(&main, &folder);
    }

    #[test]
    fn keeps_a_squash_merged_branch_with_later_work() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let folder = add_worktree(&main, "fix");

        commit_file(&folder, "a.txt", "work\n", "work");
        squash_merge(&main, "fix");
        commit_file(&folder, "b.txt", "more\n", "more");

        assert_refused_as_unmerged(&main, &folder);
    }

    #[test]
    fn force_removes_an_unmerged_worktree_with_its_branch() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let folder = add_worktree(&main, "fix");

        commit_file(&folder, "a.txt", "work\n", "work");

        let response = post(&repos(&main, None), &force_remove_request(&folder));

        assert_eq!(response.status, 204, "{}", text(&response));
        assert!(!folder.exists());
        assert!(!has_branch(&main, "fix"));
    }

    #[test]
    fn force_keeps_an_unmerged_worktree_with_untracked_files() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let folder = add_worktree(&main, "fix");

        commit_file(&folder, "a.txt", "work\n", "work");
        fs::write(folder.join("b.txt"), "draft\n").unwrap();

        let response = post(&repos(&main, None), &force_remove_request(&folder));

        assert_eq!(response.status, 409, "{}", text(&response));
        assert!(folder.exists());
        assert!(has_branch(&main, "fix"));
    }

    #[test]
    fn removes_a_squash_merged_worktree_with_its_branch() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, None);
        let folder = add_worktree(&main, "fix");

        commit_file(&folder, "a.txt", "one\n", "first");
        commit_file(&folder, "b.txt", "two\n", "second");
        squash_merge(&main, "fix");
        commit_file(&main, "c.txt", "later\n", "later main work");

        let response = post(&repos, &remove_request(&folder));

        assert_eq!(response.status, 204, "{}", text(&response));
        assert!(!folder.exists());
        assert!(!has_branch(&main, "fix"));
    }

    #[test]
    fn removes_a_worktree_merged_into_the_upstream_only() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let folder = add_worktree(&main, "fix");

        commit_file(&folder, "a.txt", "work\n", "work");
        git(&main, &["branch", "-q", "upstream-main"]);
        git(&main, &["branch", "-q", "-u", "upstream-main"]);
        git(&main, &["switch", "-q", "upstream-main"]);
        squash_merge(&main, "fix");
        git(&main, &["switch", "-q", "main"]);

        let response = post(&repos(&main, None), &remove_request(&folder));

        assert_eq!(response.status, 204, "{}", text(&response));
        assert!(!has_branch(&main, "fix"));
    }

    #[test]
    fn refuses_a_dirty_worktree() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let folder = add_worktree(&main, "fix");

        fs::write(folder.join("draft.txt"), "draft").unwrap();

        let response = post(&repos(&main, None), &remove_request(&folder));

        assert_eq!(response.status, 409);
        assert!(text(&response).contains("untracked"), "{}", text(&response));
        assert!(folder.join("draft.txt").exists());
        assert!(has_branch(&main, "fix"));
    }

    #[test]
    fn refuses_the_main_checkout_and_unlisted_folders() {
        let dir = tempfile::tempdir().unwrap();
        let Some(main) = main_checkout(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = repos(&main, None);

        for path in [main.clone(), main.parent().unwrap().join("unknown")] {
            let response = post(&repos, &remove_request(&path));

            assert_eq!(response.status, 404, "{}", path.display());
        }

        let mut no_path = remove_request(&main);
        no_path.target = "/api/worktrees/remove".to_string();
        assert_eq!(post(&repos, &no_path).status, 404);

        let mut foreign = remove_request(&main);
        foreign
            .headers
            .push(("Origin".to_string(), "http://evil".to_string()));
        assert_eq!(post(&repos, &foreign).status, 403);

        assert!(main.exists());
    }
}
