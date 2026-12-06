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

//! Watches the PRs of live review sessions for new commits.
//! Routes: `GET /api/notifications` and `POST /api/notifications/dismiss?path=<worktree>&number=<N>`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use jam_factory_store::SessionEntry;
use jam_factory_store::git::GitMode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::api::{json_response, query_field, same_origin, segments};
use super::http::{Request, Response};
use super::prs::{self, PrCache, Runner, SystemRunner, list_prs, pr_number};
use super::repos::{self, Repo, RepoList};
use super::worktrees::linked_worktree;
use crate::store::Store;

const TEXT: &str = "text/plain; charset=utf-8";

/// How often the watch thread scans the sessions.
pub const SCAN_EVERY: Duration = Duration::from_secs(5);

/// How often the watch thread polls GitHub.
pub const POLL_EVERY: Duration = Duration::from_secs(5 * 60);

/// A watched PR of the main checkout `repo`, reviewed in the linked worktree `worktree` on the branch `branch`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Watch {
    pub repo: String,
    pub number: u64,
    pub worktree: String,
    #[serde(default)]
    pub branch: Option<String>,
    pub head: Option<String>,
    pub dismissed: Option<String>,
    /// Whether the PR is merged or closed.
    #[serde(default)]
    pub ended: bool,
}

/// A watched PR whose head moved past its worktree's HEAD.
#[derive(Debug, PartialEq, Serialize)]
pub struct Notification {
    pub repo: String,
    pub number: u64,
    pub worktree: String,
    pub head: String,
}

/// The content of the watches file.
#[derive(Serialize, Deserialize)]
struct File {
    watches: Vec<Watch>,
}

/// The watches, the last known HEAD and branch of each worktree by its path, and the (worktree, head) pairs whose worktree holds the head.
#[derive(Default)]
struct State {
    watches: Vec<Watch>,
    heads: HashMap<String, String>,
    branches: HashMap<String, String>,
    held: HashSet<(String, String)>,
}

/// The watches kept in `file`, or in memory only without one.
pub struct Watches {
    file: Option<PathBuf>,
    state: Mutex<State>,
}

impl Watches {
    /// The watches in `file`, or none when it is `None`, missing, unreadable or invalid.
    pub fn load(file: Option<PathBuf>) -> Watches {
        let watches = file.as_deref().map(read).unwrap_or_default();

        Watches {
            file,
            state: Mutex::new(State {
                watches,
                heads: HashMap::new(),
                branches: HashMap::new(),
                held: HashSet::new(),
            }),
        }
    }

    /// The watches, in order.
    pub fn list(&self) -> Vec<Watch> {
        self.state().watches.clone()
    }

    /// The notification of each live watch whose head is known, differs from its worktree's known HEAD, is not held by its worktree and is not dismissed.
    /// A watch with a branch notifies only while its worktree is on that branch.
    pub fn notifications(&self) -> Vec<Notification> {
        let state = self.state();

        state
            .watches
            .iter()
            .filter(|watch| !watch.ended)
            .filter_map(|watch| {
                let head = watch.head.as_ref()?;
                let local = state.heads.get(&watch.worktree)?;
                let held = state.held.contains(&(watch.worktree.clone(), head.clone()));

                let on_branch = watch
                    .branch
                    .as_ref()
                    .is_none_or(|branch| state.branches.get(&watch.worktree) == Some(branch));

                let notifies =
                    on_branch && head != local && !held && watch.dismissed.as_ref() != Some(head);

                notifies.then(|| Notification {
                    repo: watch.repo.clone(),
                    number: watch.number,
                    worktree: watch.worktree.clone(),
                    head: head.clone(),
                })
            })
            .collect()
    }

    /// Dismisses the head of the live watch of the PR `number` in `worktree`, or returns false when there is no such watch.
    pub fn dismiss(&self, worktree: &str, number: u64) -> bool {
        let mut found = false;

        self.update(|watches| {
            let watch = watches
                .iter_mut()
                .find(|watch| !watch.ended && watch.worktree == worktree && watch.number == number);

            if let Some(watch) = watch {
                watch.dismissed = watch.head.clone();
                found = true;
            }
        });

        found
    }

    /// Keeps `head` as the HEAD of `worktree`.
    pub fn set_local_head(&self, worktree: &str, head: &str) {
        self.state()
            .heads
            .insert(worktree.to_string(), head.to_string());
    }

    /// Keeps `head` as the HEAD of `worktree` and as the head of its watch of the PR `number`, and saves.
    pub fn refreshed(&self, worktree: &str, number: u64, head: &str) {
        let mut state = self.state();

        state.heads.insert(worktree.to_string(), head.to_string());

        let watch = state
            .watches
            .iter_mut()
            .find(|watch| watch.worktree == worktree && watch.number == number)
            .filter(|watch| watch.head.as_deref() != Some(head));

        if let Some(watch) = watch {
            watch.head = Some(head.to_string());
            self.save(&state.watches);
        }
    }

    /// Watches the PR of each live review session, drops the watches of removed worktrees, reads each worktree's HEAD
    /// and branch, and checks whether it holds its watch's head. It returns true when it added a watch.
    pub fn scan(&self, store: &dyn Store, repos: &dyn RepoList, runner: &dyn Runner) -> bool {
        let added = self.register(store, repos);

        self.update(|watches| watches.retain(|watch| Path::new(&watch.worktree).is_dir()));

        let mut held = HashSet::new();

        for watch in self.list() {
            let worktree = Path::new(&watch.worktree);

            if let Ok(head) = runner.git(worktree, GitMode::Safe, &["rev-parse", "HEAD"]) {
                self.set_local_head(&watch.worktree, head.trim());
            }

            let branch_of = ["symbolic-ref", "--short", "-q", "HEAD"];

            if let Ok(branch) = runner.git(worktree, GitMode::Safe, &branch_of) {
                self.state()
                    .branches
                    .insert(watch.worktree.clone(), branch.trim().to_string());
            }

            held.extend(self.held_pair(&watch, runner));
        }

        self.state().held = held;

        added
    }

    /// Stores the GitHub head of each PR with a live watch, and ends the watches of merged or closed PRs.
    pub fn poll_github(&self, repos: &dyn RepoList, runner: &dyn Runner, cache: &PrCache) {
        let watches = self.list();

        let Ok(paths) = repos.paths() else {
            return;
        };

        let watched: Vec<PathBuf> = paths
            .into_iter()
            .filter(|path| {
                watches
                    .iter()
                    .any(|watch| !watch.ended && Path::new(&watch.repo) == path)
            })
            .collect();

        for main in repos::list(&watched) {
            self.poll_main(&main, runner, cache);
        }
    }

    /// Adds a watch for each live review session in a linked worktree without one, and returns true when it added one.
    fn register(&self, store: &dyn Store, repos: &dyn RepoList) -> bool {
        let Ok(sessions) = store.list_sessions() else {
            return false;
        };

        let watched = self.list();

        let found: Vec<Watch> = sessions
            .iter()
            .filter_map(review_pr)
            .filter(|(number, worktree)| {
                !watched
                    .iter()
                    .any(|watch| watch.number == *number && watch.worktree == *worktree)
            })
            .filter(|(_, worktree)| Path::new(worktree).is_dir())
            .filter_map(|(number, worktree)| {
                let (main, linked) = linked_worktree(repos, Path::new(worktree))?;

                Some(Watch {
                    repo: main.path,
                    number,
                    worktree: linked.path,
                    branch: linked.branch,
                    head: None,
                    dismissed: None,
                    ended: false,
                })
            })
            .collect();

        let mut added = false;

        self.update(|watches| {
            for watch in found {
                let exists = watches
                    .iter()
                    .any(|other| other.repo == watch.repo && other.number == watch.number);

                if !exists {
                    watches.push(watch);
                    added = true;
                }
            }
        });

        added
    }

    /// The (worktree, head) pair of `watch` when its head differs from the worktree's known HEAD and is an ancestor of it.
    fn held_pair(&self, watch: &Watch, runner: &dyn Runner) -> Option<(String, String)> {
        let head = watch.head.as_ref()?;
        let local = self.state().heads.get(&watch.worktree).cloned()?;

        if *head == local {
            return None;
        }

        let worktree = Path::new(&watch.worktree);
        let is_ancestor = ["merge-base", "--is-ancestor", head.as_str(), "HEAD"];

        runner.git(worktree, GitMode::Safe, &is_ancestor).ok()?;

        Some((watch.worktree.clone(), head.clone()))
    }

    /// Stores the GitHub head of each PR of `main` with a live watch, and ends the watches of its merged or closed PRs.
    fn poll_main(&self, main: &Repo, runner: &dyn Runner, cache: &PrCache) {
        let Ok(prs) = list_prs(main, runner, cache) else {
            return;
        };

        let mut heads = HashMap::new();
        let mut ended = Vec::new();

        let watches = self.list();
        let live = watches
            .iter()
            .filter(|watch| watch.repo == main.path && !watch.ended);

        for watch in live {
            match prs.iter().find(|pr| pr.number == watch.number) {
                Some(pr) if !pr.head.is_empty() => {
                    heads.insert(watch.number, pr.head.clone());
                }
                Some(_) => {}
                None if is_closed(main, watch.number, runner) => ended.push(watch.number),
                None => {}
            }
        }

        self.update(|watches| {
            for watch in watches.iter_mut().filter(|watch| watch.repo == main.path) {
                if ended.contains(&watch.number) {
                    watch.ended = true;
                }

                if let Some(head) = heads.get(&watch.number) {
                    watch.head = Some(head.clone());
                }
            }
        });
    }

    /// Runs `change` on the watches under the lock, and saves them when they changed.
    pub(super) fn update(&self, change: impl FnOnce(&mut Vec<Watch>)) {
        let mut state = self.state();
        let before = state.watches.clone();

        change(&mut state.watches);

        if state.watches != before {
            self.save(&state.watches);
        }
    }

    /// Writes `watches` to the file, or logs why it cannot.
    fn save(&self, watches: &[Watch]) {
        let Some(file) = &self.file else {
            return;
        };

        if let Err(error) = write(file, watches) {
            eprintln!("jam-board: cannot write {}: {error}", file.display());
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Answers `GET /api/notifications` with the notifications of `watches`.
pub fn get(watches: &Watches) -> Response {
    json_response(&json!({ "notifications": watches.notifications() }))
}

/// Answers `POST /api/notifications/dismiss` by dismissing the watch of the PR in `number` in the worktree in `path`.
pub fn post(watches: &Watches, request: &Request) -> Response {
    if !same_origin(request) {
        return Response::error(403);
    }

    let segments = segments(&request.target);

    let ["", "api", "notifications", "dismiss"] = segments.as_slice() else {
        return Response::error(404);
    };

    let Some(path) = query_field(&request.target, "path") else {
        return Response::error(404);
    };

    let Some(number) = pr_number(&request.target) else {
        return Response::error(404);
    };

    if !watches.dismiss(&path, number) {
        return Response::error(404);
    }

    Response::new(204, TEXT, Vec::new())
}

/// Starts the thread that keeps `watches` up to date with `store`, `repos` and GitHub until `stop` is set.
pub fn start(
    watches: Arc<Watches>,
    store: Arc<dyn Store>,
    repos: Arc<dyn RepoList>,
    stop: Arc<AtomicBool>,
) -> io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("jam-board-watch".to_string())
        .spawn(move || run(&watches, store.as_ref(), repos.as_ref(), &stop))
}

/// Polls GitHub, then scans every `SCAN_EVERY` and polls GitHub after a new watch or every `POLL_EVERY`, until `stop` is set.
fn run(watches: &Watches, store: &dyn Store, repos: &dyn RepoList, stop: &AtomicBool) {
    let runner = SystemRunner { bin: None };

    watches.poll_github(repos, &runner, &prs::CACHE);
    let mut polled = Instant::now();

    while !stop.load(Ordering::SeqCst) {
        let added = watches.scan(store, repos, &runner);

        if added || polled.elapsed() >= POLL_EVERY {
            watches.poll_github(repos, &runner, &prs::CACHE);
            polled = Instant::now();
        }

        thread::sleep(SCAN_EVERY);
    }
}

/// The PR and the worktree of `entry` when it is a live review session with both.
fn review_pr(entry: &SessionEntry) -> Option<(u64, &str)> {
    let data = entry.data.as_ref()?;

    if data.get("flow").and_then(Value::as_str) != Some("review") {
        return None;
    }

    if data.get("archived").and_then(Value::as_bool) == Some(true) {
        return None;
    }

    let number = data
        .get("pr")
        .and_then(Value::as_u64)
        .filter(|pr| *pr > 0)?;
    let worktree = data.get("worktree").and_then(Value::as_str)?;

    Some((number, worktree))
}

/// Whether `gh pr view` in `main` gives the PR `number` as merged or closed.
fn is_closed(main: &Repo, number: u64, runner: &dyn Runner) -> bool {
    let number = number.to_string();
    let view = ["pr", "view", &number, "--json", "state"];

    let Ok(json) = runner.run(Path::new(&main.path), "gh", &view) else {
        return false;
    };

    let state = serde_json::from_str::<Value>(&json)
        .ok()
        .and_then(|reply| reply.get("state")?.as_str().map(str::to_string));

    matches!(state.as_deref(), Some("MERGED" | "CLOSED"))
}

/// The watches in `path`, or none when it is missing, unreadable or invalid.
fn read(path: &Path) -> Vec<Watch> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => {
            eprintln!("jam-board: cannot read {}: {error}", path.display());
            return Vec::new();
        }
    };

    match serde_json::from_str::<File>(&text) {
        Ok(file) => file.watches,
        Err(error) => {
            eprintln!("jam-board: cannot read {}: {error}", path.display());
            Vec::new()
        }
    }
}

/// Writes `watches` to a `.tmp` file next to `path`, then renames it over `path`.
fn write(path: &Path, watches: &[Watch]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    let temp = PathBuf::from(temp);

    let text = serde_json::to_string_pretty(&File {
        watches: watches.to_vec(),
    })?;

    let written = fs::write(&temp, text).and_then(|()| fs::rename(&temp, path));

    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }

    written
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::fs;
    use std::process::{Command, Stdio};

    use jam_factory_store::{Category, FileRead, SessionRef, StoreError};
    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    use serde_json::{Value, json};

    use super::*;
    use crate::server::prs::LIST_FIELDS;
    use crate::server::repos::FixedRepos;

    /// A runner call: the folder, the program and its arguments.
    type Call = (PathBuf, String, Vec<String>);

    /// A runner reply: the stdout, or the error.
    type Reply = Result<String, String>;

    /// A store that lists its sessions and supports nothing else.
    struct SessionsStore(Vec<SessionEntry>);

    impl Store for SessionsStore {
        fn list_sessions(&self) -> Result<Vec<SessionEntry>, StoreError> {
            Ok(self.0.clone())
        }

        fn list_files(&self, _s: &SessionRef) -> Result<Vec<String>, StoreError> {
            unreachable!("lists no files")
        }

        fn read_file(&self, _s: &SessionRef, _path: &str) -> Result<FileRead, StoreError> {
            unreachable!("reads no file")
        }

        fn write_file(
            &self,
            _s: &SessionRef,
            _path: &str,
            _content: &str,
            _expected_version: &str,
        ) -> Result<String, StoreError> {
            unreachable!("writes no file")
        }

        fn create_file(
            &self,
            _s: &SessionRef,
            _path: &str,
            _content: &str,
        ) -> Result<String, StoreError> {
            unreachable!("creates no file")
        }

        fn archive_session(&self, _s: &SessionRef) -> Result<(), StoreError> {
            unreachable!("archives no session")
        }
    }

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

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    fn ok(text: &str) -> Reply {
        Ok(text.to_string())
    }

    fn err(text: &str) -> Reply {
        Err(text.to_string())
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

    /// The canonical main checkout `o/r/main` under `dir` with one commit, and its linked worktree `o/r/feature`, or `None` without git.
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

    /// The list entry of a session of `o/r` with the `session.json` content `data`.
    fn entry(data: Value) -> SessionEntry {
        let id = "session-20261206-1554-11ac6c4";

        SessionEntry {
            org: "o".to_string(),
            repo: "r".to_string(),
            branch: "feature".to_string(),
            session: id.to_string(),
            category: Category::of(id).unwrap(),
            data: Some(data),
            error: None,
        }
    }

    /// The watch of PR 12 of the main checkout `main` in `worktree` on the branch `feature`, with `head`.
    fn watch_in(main: &Path, worktree: &Path, head: Option<&str>) -> Watch {
        Watch {
            repo: main.display().to_string(),
            number: 12,
            worktree: worktree.display().to_string(),
            branch: Some("feature".to_string()),
            head: head.map(str::to_string),
            dismissed: None,
            ended: false,
        }
    }

    /// The watches holding `watch` alone, kept in memory.
    fn watching(watch: Watch) -> Watches {
        let watches = Watches::load(None);
        watches.update(|list| list.push(watch));

        watches
    }

    /// The `gh pr list` entry of the PR `number` with the head sha `head`.
    fn listed(number: u64, head: &str) -> Value {
        json!({
            "number": number,
            "title": format!("PR {number}"),
            "author": { "login": "alice" },
            "baseRefName": "main",
            "headRefName": "feature",
            "headRefOid": head,
            "isCrossRepository": false,
            "isDraft": false,
            "additions": 1,
            "deletions": 1,
            "url": format!("https://github.com/o/r/pull/{number}"),
            "updatedAt": "2026-12-06T10:00:00Z",
        })
    }

    /// The safe `git` call with `args` in `dir`.
    fn git_call(dir: &Path, args: &[&str]) -> Call {
        let all = [GitMode::Safe.options().as_slice(), args].concat();

        (dir.to_path_buf(), "git".to_string(), strings(&all))
    }

    /// The `gh` call with `args` in the main checkout `main`.
    fn gh_call(main: &Path, args: &[&str]) -> Call {
        (main.to_path_buf(), "gh".to_string(), strings(args))
    }

    /// The `gh pr list` call in the main checkout `main`.
    fn list_call(main: &Path) -> Call {
        gh_call(
            main,
            &[
                "pr",
                "list",
                "--state",
                "open",
                "--limit",
                "100",
                "--json",
                LIST_FIELDS,
            ],
        )
    }

    /// The watch of PR 42 of `/m` in `/m-fix` on any branch, with `head` and `dismissed`.
    fn watch(head: Option<&str>, dismissed: Option<&str>) -> Watch {
        Watch {
            repo: "/m".to_string(),
            number: 42,
            worktree: "/m-fix".to_string(),
            branch: None,
            head: head.map(str::to_string),
            dismissed: dismissed.map(str::to_string),
            ended: false,
        }
    }

    /// The notifications of `watch` alone, with the local HEAD `aaa` in `/m-fix`.
    fn notifications_of(watch: Watch) -> Vec<Notification> {
        let watches = Watches::load(None);
        watches.update(|list| list.push(watch));
        watches.set_local_head("/m-fix", "aaa");

        watches.notifications()
    }

    /// The JSON in the file at `path`.
    fn parsed(path: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    }

    /// A `POST` on `/api/notifications/dismiss` with the query `query`, from the board's host.
    fn dismiss_request(query: &str) -> Request {
        Request {
            method: "POST".to_string(),
            target: format!("/api/notifications/dismiss{query}"),
            headers: vec![("Host".to_string(), "127.0.0.1:1".to_string())],
            body: Vec::new(),
        }
    }

    /// The `?path=` query of the worktree at `path`.
    fn path_query(path: &str) -> String {
        format!("?path={}", utf8_percent_encode(path, NON_ALPHANUMERIC))
    }

    /// The `?path=…&number=…` query of the PR `number` in the worktree at `path`.
    fn dismiss_query(path: &str, number: &str) -> String {
        format!("{}&number={number}", path_query(path))
    }

    /// The PR numbers of the notifications of `watches`.
    fn notified(watches: &Watches) -> Vec<u64> {
        watches
            .notifications()
            .iter()
            .map(|notification| notification.number)
            .collect()
    }

    #[test]
    fn a_missing_file_has_no_watches() {
        let dir = tempfile::tempdir().unwrap();

        let watches = Watches::load(Some(dir.path().join("watches.json")));

        assert_eq!(watches.list(), vec![]);
    }

    #[test]
    fn a_corrupt_file_starts_empty() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("watches.json");
        fs::write(&file, "{").unwrap();

        let watches = Watches::load(Some(file.clone()));

        assert_eq!(watches.list(), vec![]);

        watches.update(|list| list.push(watch(Some("bbb"), None)));

        assert_eq!(parsed(&file)["watches"][0]["number"], 42);
    }

    #[test]
    fn watches_survive_a_reload() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("watches.json");

        Watches::load(Some(file.clone())).update(|list| list.push(watch(Some("bbb"), None)));

        assert_eq!(
            Watches::load(Some(file.clone())).list(),
            vec![watch(Some("bbb"), None)]
        );
        assert_eq!(
            parsed(&file),
            json!({"watches":[{"repo":"/m","number":42,"worktree":"/m-fix","branch":null,"head":"bbb","dismissed":null,"ended":false}]})
        );
    }

    #[test]
    fn a_failed_save_keeps_the_watches() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("blocker");
        fs::write(&blocker, "").unwrap();

        let watches = Watches::load(Some(blocker.join("watches.json")));
        watches.update(|list| list.push(watch(Some("bbb"), None)));

        assert_eq!(watches.list(), vec![watch(Some("bbb"), None)]);
    }

    #[test]
    fn the_notify_rule() {
        assert_eq!(notifications_of(watch(None, None)), vec![]);
        assert_eq!(notifications_of(watch(Some("aaa"), None)), vec![]);
        assert_eq!(
            notifications_of(watch(Some("bbb"), None)),
            vec![Notification {
                repo: "/m".to_string(),
                number: 42,
                worktree: "/m-fix".to_string(),
                head: "bbb".to_string(),
            }]
        );
        assert_eq!(notifications_of(watch(Some("bbb"), Some("bbb"))), vec![]);
        assert_eq!(notifications_of(watch(Some("ccc"), Some("bbb"))).len(), 1);

        let ended = Watch {
            ended: true,
            ..watch(Some("bbb"), None)
        };

        assert_eq!(notifications_of(ended), vec![]);
    }

    #[test]
    fn an_unknown_local_head_does_not_notify() {
        let watches = Watches::load(None);
        watches.update(|list| list.push(watch(Some("bbb"), None)));

        assert_eq!(watches.notifications(), vec![]);
    }

    #[test]
    fn dismiss_sets_the_dismissed_head() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("watches.json");

        let watches = Watches::load(Some(file.clone()));
        watches.update(|list| list.push(watch(Some("bbb"), None)));

        assert!(watches.dismiss("/m-fix", 42));
        assert_eq!(watches.list(), vec![watch(Some("bbb"), Some("bbb"))]);
        assert_eq!(
            Watches::load(Some(file)).list(),
            vec![watch(Some("bbb"), Some("bbb"))]
        );

        assert!(!watches.dismiss("/other", 42));
        assert!(!watches.dismiss("/m-fix", 43));
    }

    #[test]
    fn dismiss_targets_the_pr() {
        let other = Watch {
            number: 43,
            ..watch(Some("bbb"), None)
        };

        let watches = watching(watch(Some("bbb"), None));
        watches.update(|list| list.push(other));
        watches.set_local_head("/m-fix", "aaa");

        assert_eq!(notified(&watches), [42, 43]);

        assert!(watches.dismiss("/m-fix", 43));
        assert_eq!(notified(&watches), [42]);
    }

    #[test]
    fn no_file_never_writes() {
        let dir = tempfile::tempdir().unwrap();

        let watches = Watches::load(None);
        watches.update(|list| list.push(watch(Some("bbb"), None)));

        assert!(watches.dismiss("/m-fix", 42));
        assert_eq!(watches.list(), vec![watch(Some("bbb"), Some("bbb"))]);
        assert!(fs::read_dir(dir.path()).unwrap().next().is_none());
    }

    #[test]
    fn a_live_review_session_registers_a_watch() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = FixedRepos(vec![main.clone()]);
        let store = SessionsStore(vec![entry(
            json!({ "flow": "review", "pr": 12, "worktree": feature }),
        )]);
        let runner = StubRunner::new(Vec::new());
        let watches = Watches::load(None);

        assert!(watches.scan(&store, &repos, &runner));
        assert_eq!(watches.list(), vec![watch_in(&main, &feature, None)]);

        assert!(!watches.scan(&store, &repos, &runner));
        assert_eq!(watches.list(), vec![watch_in(&main, &feature, None)]);
    }

    #[test]
    fn other_sessions_register_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let unlisted = main.parent().unwrap().join("unlisted");
        fs::create_dir(&unlisted).unwrap();

        let repos = FixedRepos(vec![main.clone()]);
        let runner = StubRunner::new(Vec::new());

        for data in [
            json!({ "flow": "build", "pr": 12, "worktree": feature }),
            json!({ "flow": "vibe", "worktree": feature }),
            json!({ "flow": "review", "worktree": feature }),
            json!({ "flow": "review", "pr": 12, "worktree": feature, "archived": true }),
            json!({ "flow": "review", "pr": 12, "worktree": main }),
            json!({ "flow": "review", "pr": 12, "worktree": unlisted }),
        ] {
            let watches = Watches::load(None);
            let store = SessionsStore(vec![entry(data.clone())]);

            assert!(!watches.scan(&store, &repos, &runner), "{data}");
            assert_eq!(watches.list(), vec![], "{data}");
        }
    }

    #[test]
    fn a_removed_worktree_drops_its_watch() {
        let dir = tempfile::tempdir().unwrap();
        let kept = fs::canonicalize(dir.path()).unwrap();
        let gone = kept.join("gone");
        let main = Path::new("/s/o/r/main");

        let watches = watching(watch_in(main, &gone, Some("bbb")));
        watches.update(|list| list.push(watch_in(main, &kept, Some("bbb"))));

        let runner = StubRunner::new(Vec::new());
        watches.scan(&SessionsStore(Vec::new()), &FixedRepos(Vec::new()), &runner);

        assert_eq!(watches.list(), vec![watch_in(main, &kept, Some("bbb"))]);
    }

    #[test]
    fn scan_reads_each_worktree_head() {
        let dir = tempfile::tempdir().unwrap();
        let worktree = fs::canonicalize(dir.path()).unwrap();
        let main = Path::new("/s/o/r/main");
        let sessions = SessionsStore(Vec::new());
        let repos = FixedRepos(Vec::new());

        let watches = watching(watch_in(main, &worktree, Some("bbb")));
        let runner = StubRunner::new(vec![ok("aaa\n"), ok("feature\n")]);

        watches.scan(&sessions, &repos, &runner);

        assert_eq!(watches.notifications().len(), 1);

        assert_eq!(
            runner.calls(),
            [
                git_call(&worktree, &["rev-parse", "HEAD"]),
                git_call(&worktree, &["symbolic-ref", "--short", "-q", "HEAD"]),
                git_call(&worktree, &["merge-base", "--is-ancestor", "bbb", "HEAD"]),
            ]
        );

        watches.update(|list| list[0].head = Some("aaa".to_string()));

        assert_eq!(watches.notifications(), vec![]);

        watches.update(|list| list[0].head = Some("bbb".to_string()));
        watches.scan(&sessions, &repos, &StubRunner::new(vec![err("fatal")]));

        assert_eq!(
            watches.notifications().len(),
            1,
            "a failed read keeps HEAD and the branch"
        );
    }

    #[test]
    fn a_watch_on_another_branch_does_not_notify() {
        let dir = tempfile::tempdir().unwrap();
        let worktree = fs::canonicalize(dir.path()).unwrap();
        let main = Path::new("/s/o/r/main");
        let sessions = SessionsStore(Vec::new());
        let repos = FixedRepos(Vec::new());

        let watches = watching(Watch {
            branch: Some("pr-12".to_string()),
            ..watch_in(main, &worktree, Some("bbb"))
        });

        let on_13 = StubRunner::new(vec![ok("aaa\n"), ok("pr-13\n")]);
        watches.scan(&sessions, &repos, &on_13);

        assert_eq!(watches.notifications(), vec![]);

        let on_12 = StubRunner::new(vec![ok("aaa\n"), ok("pr-12\n")]);
        watches.scan(&sessions, &repos, &on_12);

        assert_eq!(watches.notifications().len(), 1);
    }

    #[test]
    fn a_worktree_ahead_of_the_head_does_not_notify() {
        let dir = tempfile::tempdir().unwrap();
        let worktree = fs::canonicalize(dir.path()).unwrap();
        let main = Path::new("/s/o/r/main");

        let watches = watching(watch_in(main, &worktree, Some("bbb")));
        let runner = StubRunner::new(vec![ok("ccc\n"), ok("feature\n"), ok("")]);

        watches.scan(&SessionsStore(Vec::new()), &FixedRepos(Vec::new()), &runner);

        assert_eq!(watches.notifications(), vec![]);
        assert_eq!(
            runner.calls(),
            [
                git_call(&worktree, &["rev-parse", "HEAD"]),
                git_call(&worktree, &["symbolic-ref", "--short", "-q", "HEAD"]),
                git_call(&worktree, &["merge-base", "--is-ancestor", "bbb", "HEAD"]),
            ]
        );
    }

    #[test]
    fn an_unknown_head_still_notifies() {
        let dir = tempfile::tempdir().unwrap();
        let worktree = fs::canonicalize(dir.path()).unwrap();
        let main = Path::new("/s/o/r/main");

        let watches = watching(watch_in(main, &worktree, Some("bbb")));
        let runner = StubRunner::new(vec![
            ok("ccc\n"),
            ok("feature\n"),
            err("fatal: not a valid commit"),
        ]);

        watches.scan(&SessionsStore(Vec::new()), &FixedRepos(Vec::new()), &runner);

        assert_eq!(watches.notifications().len(), 1);
    }

    #[test]
    fn poll_stores_the_pr_head() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = FixedRepos(vec![main.clone()]);
        let watches = watching(watch_in(&main, &feature, None));
        let runner = StubRunner::new(vec![ok(&json!([listed(12, "bbb")]).to_string())]);
        let cache = PrCache::default();

        watches.poll_github(&repos, &runner, &cache);

        assert_eq!(watches.list(), vec![watch_in(&main, &feature, Some("bbb"))]);
        assert_eq!(runner.calls(), [list_call(&main)]);

        let cached = cache.list(&main.display().to_string()).unwrap();
        let heads: Vec<(u64, &str)> = cached
            .iter()
            .map(|pr| (pr.number, pr.head.as_str()))
            .collect();

        assert_eq!(heads, [(12, "bbb")]);
    }

    #[test]
    fn a_merged_or_closed_pr_ends_its_watch() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = FixedRepos(vec![main.clone()]);

        for (state, ended) in [("MERGED", true), ("CLOSED", true), ("OPEN", false)] {
            let watches = watching(watch_in(&main, &feature, Some("bbb")));
            let view = json!({ "state": state }).to_string();
            let runner = StubRunner::new(vec![ok("[]"), ok(&view)]);

            watches.poll_github(&repos, &runner, &PrCache::default());

            let expected = Watch {
                ended,
                ..watch_in(&main, &feature, Some("bbb"))
            };

            assert_eq!(watches.list(), vec![expected], "{state}");
            assert_eq!(
                runner.calls(),
                [
                    list_call(&main),
                    gh_call(&main, &["pr", "view", "12", "--json", "state"]),
                ],
                "{state}"
            );
        }
    }

    #[test]
    fn an_ended_watch_stays_ended() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = FixedRepos(vec![main.clone()]);
        let store = SessionsStore(vec![entry(
            json!({ "flow": "review", "pr": 12, "worktree": feature }),
        )]);
        let watches = Watches::load(None);

        assert!(watches.scan(&store, &repos, &StubRunner::new(Vec::new())));

        let merged = json!({ "state": "MERGED" }).to_string();
        let runner = StubRunner::new(vec![ok("[]"), ok(&merged)]);
        watches.poll_github(&repos, &runner, &PrCache::default());

        let ended = Watch {
            ended: true,
            ..watch_in(&main, &feature, None)
        };

        assert_eq!(watches.list(), vec![ended.clone()]);

        assert!(!watches.scan(&store, &repos, &StubRunner::new(Vec::new())));
        assert_eq!(watches.list(), vec![ended]);

        let runner = StubRunner::new(Vec::new());
        watches.poll_github(&repos, &runner, &PrCache::default());

        assert!(runner.calls().is_empty());
        assert!(!watches.dismiss(&feature.display().to_string(), 12));
    }

    #[test]
    fn an_ended_watch_goes_with_its_worktree() {
        let dir = tempfile::tempdir().unwrap();
        let worktree = fs::canonicalize(dir.path()).unwrap().join("feature");
        fs::create_dir(&worktree).unwrap();

        let main = Path::new("/s/o/r/main");
        let sessions = SessionsStore(Vec::new());
        let repos = FixedRepos(Vec::new());

        let ended = Watch {
            ended: true,
            ..watch_in(main, &worktree, Some("bbb"))
        };
        let watches = watching(ended.clone());

        watches.scan(&sessions, &repos, &StubRunner::new(Vec::new()));

        assert_eq!(watches.list(), vec![ended]);

        fs::remove_dir(&worktree).unwrap();
        watches.scan(&sessions, &repos, &StubRunner::new(Vec::new()));

        assert_eq!(watches.list(), vec![]);
    }

    #[test]
    fn a_failed_gh_call_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repos = FixedRepos(vec![main.clone()]);
        let watched = watch_in(&main, &feature, Some("bbb"));

        for replies in [
            vec![err("offline")],
            vec![ok("[]"), err("offline")],
            vec![ok("[]"), ok("not json")],
        ] {
            let watches = watching(watched.clone());
            let runner = StubRunner::new(replies.clone());

            watches.poll_github(&repos, &runner, &PrCache::default());

            assert_eq!(watches.list(), vec![watched.clone()], "{replies:?}");
            assert_eq!(runner.calls().len(), replies.len(), "{replies:?}");
        }
    }

    #[test]
    fn get_lists_only_notifying_watches() {
        let current = Watch {
            number: 43,
            worktree: "/m-current".to_string(),
            ..watch(Some("aaa"), None)
        };

        let watches = watching(watch(Some("bbb"), None));
        watches.update(|list| list.push(current));
        watches.set_local_head("/m-fix", "aaa");
        watches.set_local_head("/m-current", "aaa");

        let response = get(&watches);

        assert_eq!(response.status, 200);
        assert_eq!(
            serde_json::from_slice::<Value>(&response.body).unwrap(),
            json!({ "notifications": [{ "repo": "/m", "number": 42, "worktree": "/m-fix", "head": "bbb" }] })
        );
    }

    #[test]
    fn dismiss_checks_the_origin_the_path_and_the_number() {
        let watches = watching(watch(Some("bbb"), None));
        watches.set_local_head("/m-fix", "aaa");

        let mut foreign = dismiss_request(&dismiss_query("/m-fix", "42"));
        foreign
            .headers
            .push(("Origin".to_string(), "http://evil".to_string()));

        assert_eq!(post(&watches, &foreign).status, 403);
        assert_eq!(post(&watches, &dismiss_request("")).status, 404);
        assert_eq!(
            post(&watches, &dismiss_request(&dismiss_query("/other", "42"))).status,
            404
        );
        assert_eq!(
            post(&watches, &dismiss_request(&path_query("/m-fix"))).status,
            404
        );

        for number in ["", "0", "-1", "x", "43"] {
            let request = dismiss_request(&dismiss_query("/m-fix", number));

            assert_eq!(post(&watches, &request).status, 404, "{number}");
        }

        assert_eq!(watches.notifications().len(), 1);

        let response = post(&watches, &dismiss_request(&dismiss_query("/m-fix", "42")));

        assert_eq!(response.status, 204);
        assert!(response.body.is_empty());
        assert_eq!(watches.notifications(), vec![]);
    }

    #[test]
    fn a_dismiss_survives_a_scan() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let file = dir.path().join("watches.json");
        let repos = FixedRepos(vec![main.clone()]);
        let store = SessionsStore(vec![entry(
            json!({ "flow": "review", "pr": 12, "worktree": feature }),
        )]);
        let watches = Watches::load(Some(file.clone()));

        let on_feature = || StubRunner::new(vec![ok("aaa\n"), ok("feature\n")]);

        watches.scan(&store, &repos, &on_feature());
        watches.update(|list| list[0].head = Some("bbb".to_string()));

        assert_eq!(watches.notifications().len(), 1);

        let dismiss = dismiss_request(&dismiss_query(&feature.display().to_string(), "12"));

        assert_eq!(post(&watches, &dismiss).status, 204);

        watches.scan(&store, &repos, &on_feature());

        let dismissed = Watch {
            dismissed: Some("bbb".to_string()),
            ..watch_in(&main, &feature, Some("bbb"))
        };

        assert_eq!(watches.list(), vec![dismissed.clone()]);
        assert_eq!(watches.notifications(), vec![]);
        assert_eq!(Watches::load(Some(file)).list(), vec![dismissed]);
    }
}
