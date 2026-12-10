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

//! The poll cycle that reads the board from `jam-factory-server` and the Rex session labels from `rex`.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use crate::board::{Board, build};
use crate::client::Api;
use crate::model::{Marks, Pr, PrsReply, Repo, RepoGithub, WorktreeStats};
use crate::rex;
use crate::runner::Runner;

/// The time between two poll cycles.
pub const POLL_EVERY: Duration = Duration::from_secs(5);

/// The time between two PR listings with `gh`.
pub const PRS_EVERY: Duration = Duration::from_secs(5 * 60);

/// The time between two reads of the worktree stats and of the GitHub data.
pub const STATS_EVERY: Duration = Duration::from_secs(30);

/// The board of a poll cycle, with the first error of the cycle.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    /// The board, or `None` before the first good reply from `/api/repos`.
    pub board: Option<Board>,
    pub error: Option<String>,
}

/// Polls the server and keeps the last good reply of each call.
pub struct Poller {
    user: String,
    /// The main checkouts, or `None` before the first good reply.
    repos: Option<Vec<Repo>>,
    /// The open PRs of each main checkout, keyed by its path.
    prs: HashMap<String, Vec<Pr>>,
    /// The stats of each linked worktree, keyed by its path.
    stats: HashMap<String, WorktreeStats>,
    /// The GitHub data of each main checkout, keyed by its path.
    github: HashMap<String, RepoGithub>,
    /// The paths of the main checkouts whose GitHub data was fetched with `gh`.
    github_fetched: HashSet<String>,
    marks: Marks,
    /// When the last PR listing with `gh` started, or the first good cycle, or `None` before it.
    listed_at: Option<Instant>,
    /// When the last stats read started, or `None` before it.
    stats_read_at: Option<Instant>,
    /// The paths of the main checkouts whose last PR listing with `gh` failed.
    failed_listings: HashSet<String>,
}

impl Poller {
    /// A poller of the board of the GitHub user `user`, with no reply yet.
    pub fn new(user: String) -> Poller {
        Poller {
            user,
            repos: None,
            prs: HashMap::new(),
            stats: HashMap::new(),
            github: HashMap::new(),
            github_fetched: HashSet::new(),
            marks: Marks::default(),
            listed_at: None,
            stats_read_at: None,
            failed_listings: HashSet::new(),
        }
    }

    /// Reads the repos, their PRs, the worktree stats, the GitHub data, the marks and the Rex session labels at `now`.
    /// Lists the PRs with `gh` and reads the stats and the GitHub data when `force` or when they are due.
    pub fn cycle(
        &mut self,
        api: &dyn Api,
        runner: &dyn Runner,
        now: Instant,
        force: bool,
    ) -> Snapshot {
        let mut errors = Vec::new();

        let read_repos = match repos(api) {
            Ok(repos) => {
                self.repos = Some(repos);
                true
            }
            Err(error) => {
                errors.push(error);
                false
            }
        };

        errors.extend(self.repos.iter().flatten().filter_map(repo_error));

        let list = force
            || self
                .listed_at
                .is_some_and(|at| now.duration_since(at) >= PRS_EVERY);

        for repo in self
            .repos
            .iter()
            .flatten()
            .filter(|repo| repo.error.is_none())
        {
            match prs(api, repo, list, &mut self.failed_listings) {
                Ok(Some(prs)) => {
                    self.prs.insert(repo.path.clone(), prs);
                }
                Ok(None) => {}
                Err(error) => errors.push(error),
            }
        }

        if read_repos && (list || self.listed_at.is_none()) {
            self.listed_at = Some(now);
        }

        self.read_stats(api, now, force);

        match api.marks() {
            Ok(marks) => self.marks = marks,
            Err(error) => errors.push(error),
        }

        let rex = rex::session_labels(runner).unwrap_or_default();

        let board = self.repos.as_ref().map(|repos| {
            build(
                repos,
                &self.prs,
                &self.stats,
                &self.github,
                &self.marks,
                &rex,
                &self.user,
            )
        });

        Snapshot {
            board,
            error: errors.into_iter().next(),
        }
    }

    /// Reads the stats and the GitHub data of each repo at `now`, when `force` or when they are due. Keeps the last values of a repo whose read fails.
    fn read_stats(&mut self, api: &dyn Api, now: Instant, force: bool) {
        let Some(repos) = &self.repos else {
            return;
        };

        let due = force
            || self
                .stats_read_at
                .is_none_or(|at| now.duration_since(at) >= STATS_EVERY);

        if !due {
            return;
        }

        for repo in repos.iter().filter(|repo| repo.error.is_none()) {
            if let Ok(reply) = api.stats(&repo.path) {
                let entries = reply.worktrees.into_iter();

                self.stats
                    .extend(entries.map(|stats| (stats.path.clone(), stats)));
            }

            if let Some(github) = github(api, &repo.path, force, &mut self.github_fetched) {
                self.github.insert(repo.path.clone(), github);
            }
        }

        self.stats_read_at = Some(now);
    }
}

/// The GitHub data of the main checkout `main`. Fetches it with `gh` when `force`, or when the server has none cached and `fetched` lacks `main`.
fn github(
    api: &dyn Api,
    main: &str,
    force: bool,
    fetched: &mut HashSet<String>,
) -> Option<RepoGithub> {
    if !force && let Some(cached) = api.github(main, true).ok().flatten() {
        return Some(cached);
    }

    let first = fetched.insert(main.to_string());

    if force || first {
        api.github(main, false).ok().flatten()
    } else {
        None
    }
}

/// Returns the main checkouts, without the worktrees in temp folders. Returns the error when the call fails or the config is invalid.
fn repos(api: &dyn Api) -> Result<Vec<Repo>, String> {
    let reply = api.repos()?;

    match reply.error {
        Some(error) => Err(error),
        None => Ok(reply
            .repos
            .into_iter()
            .map(Repo::without_temp_worktrees)
            .collect()),
    }
}

/// The reason the worktrees of `repo` cannot be listed, named after the repo.
fn repo_error(repo: &Repo) -> Option<String> {
    let error = repo.error.as_ref()?;

    Some(format!("{}/{}: {error}", repo.org, repo.repo))
}

/// Returns the open PRs of `repo`, or `None` when the server has none cached and no listing ran. Lists them with `gh` when `list` is set. Also lists them when the server has none cached and `failed_listings` lacks `repo`.
fn prs(
    api: &dyn Api,
    repo: &Repo,
    list: bool,
    failed_listings: &mut HashSet<String>,
) -> Result<Option<Vec<Pr>>, String> {
    if !list {
        let cached = reply_prs(repo, api.prs(&repo.path, true)?)?;

        if cached.is_some() || failed_listings.contains(&repo.path) {
            return Ok(cached);
        }
    }

    let listed = api
        .prs(&repo.path, false)
        .and_then(|reply| reply_prs(repo, reply));

    if listed.is_ok() {
        failed_listings.remove(&repo.path);
    } else {
        failed_listings.insert(repo.path.clone());
    }

    listed
}

/// Returns the PRs of `reply`, or its error prefixed with `repo`.
fn reply_prs(repo: &Repo, reply: PrsReply) -> Result<Option<Vec<Pr>>, String> {
    match reply.error {
        Some(error) => Err(format!("{}/{}: {error}", repo.org, repo.repo)),
        None => Ok(reply.prs),
    }
}

#[cfg(test)]
mod tests {
    use std::mem;
    use std::sync::{Mutex, MutexGuard};

    use serde_json::json;

    use super::*;
    use crate::board::Row;
    use crate::model::{Ci, Mark, PrsReply, ReposReply, Review, StatsReply, Worktree};

    const USER: &str = "me";

    const MAIN: &str = "/s/o/r/main";

    const UNREACHABLE: &str = "jam-factory-server not reachable on port 9";

    /// The server state the stub serves, with the calls it received.
    #[derive(Default)]
    struct Server {
        down: bool,
        repos: Vec<Repo>,
        repos_error: Option<String>,
        cached: Option<Vec<Pr>>,
        listed: Vec<Pr>,
        list_error: Option<String>,
        marks: Marks,
        stats: Vec<WorktreeStats>,
        stats_error: Option<String>,
        /// The GitHub data the server has cached.
        github_cached: Option<RepoGithub>,
        /// The GitHub data a fetch gives and caches.
        github: RepoGithub,
        calls: Vec<String>,
        /// The main checkout of each stats call.
        stats_calls: Vec<String>,
        /// Each GitHub call, as `cached {main}` or `fetch {main}`.
        github_calls: Vec<String>,
    }

    /// An `Api` that serves a `Server`. A listing fills the cache when it succeeds.
    #[derive(Default)]
    struct StubApi {
        server: Mutex<Server>,
    }

    impl StubApi {
        /// Changes the served state with `change`.
        fn set(&self, change: impl FnOnce(&mut Server)) {
            change(&mut self.server.lock().unwrap());
        }

        /// The calls since the last `take_calls`, without the stats calls.
        fn take_calls(&self) -> Vec<String> {
            mem::take(&mut self.server.lock().unwrap().calls)
        }

        /// The main checkouts of the stats calls since the last `take_stats_calls`.
        fn take_stats_calls(&self) -> Vec<String> {
            mem::take(&mut self.server.lock().unwrap().stats_calls)
        }

        /// The GitHub calls since the last `take_github_calls`.
        fn take_github_calls(&self) -> Vec<String> {
            mem::take(&mut self.server.lock().unwrap().github_calls)
        }

        /// Records `call` and fails when the server is down.
        fn reach(&self, call: String) -> Result<MutexGuard<'_, Server>, String> {
            let mut server = self.server.lock().unwrap();
            server.calls.push(call);

            if server.down {
                Err(UNREACHABLE.to_string())
            } else {
                Ok(server)
            }
        }
    }

    impl Api for StubApi {
        fn repos(&self) -> Result<ReposReply, String> {
            let server = self.reach("repos".to_string())?;

            Ok(ReposReply {
                error: server.repos_error.clone(),
                repos: server.repos.clone(),
            })
        }

        fn prs(&self, main: &str, cached: bool) -> Result<PrsReply, String> {
            let call = if cached { "cached" } else { "list" };
            let mut server = self.reach(format!("{call} {main}"))?;

            if cached {
                return Ok(PrsReply {
                    error: None,
                    prs: server.cached.clone(),
                });
            }

            if let Some(error) = server.list_error.clone() {
                return Ok(PrsReply {
                    error: Some(error),
                    prs: Some(Vec::new()),
                });
            }

            server.cached = Some(server.listed.clone());

            Ok(PrsReply {
                error: None,
                prs: Some(server.listed.clone()),
            })
        }

        fn marks(&self) -> Result<Marks, String> {
            let server = self.reach("marks".to_string())?;

            Ok(server.marks.clone())
        }

        fn stats(&self, main: &str) -> Result<StatsReply, String> {
            let mut server = self.server.lock().unwrap();
            server.stats_calls.push(main.to_string());

            if server.down {
                return Err(UNREACHABLE.to_string());
            }

            if let Some(error) = server.stats_error.clone() {
                return Err(error);
            }

            Ok(StatsReply {
                worktrees: server.stats.clone(),
            })
        }

        fn github(&self, main: &str, cached: bool) -> Result<Option<RepoGithub>, String> {
            let mut server = self.server.lock().unwrap();
            let call = if cached { "cached" } else { "fetch" };
            server.github_calls.push(format!("{call} {main}"));

            if server.down {
                return Err(UNREACHABLE.to_string());
            }

            if cached {
                return Ok(server.github_cached.clone());
            }

            server.github_cached = Some(server.github.clone());

            Ok(Some(server.github.clone()))
        }

        fn checkout(&self, _main: &str, _number: u64) -> Result<String, String> {
            unreachable!("the poller never checks out a PR")
        }

        fn add_worktree(&self, _main: &str, _name: &str) -> Result<String, String> {
            unreachable!("the poller never adds a worktree")
        }

        fn open(&self, _tool: &str, _worktree: &str) -> Result<(), String> {
            unreachable!("the poller never opens a worktree")
        }

        fn dismiss(&self, _worktree: &str, _number: u64) -> Result<(), String> {
            unreachable!("the poller never dismisses a mark")
        }

        fn remove(&self, _worktree: &str, _force: bool) -> Result<(), String> {
            unreachable!("the poller never removes a worktree")
        }
    }

    /// A runner that answers `rex api call session.list` with a session for each of `labels`, or fails when `failing`. It counts its calls.
    #[derive(Default)]
    struct StubRunner {
        labels: Vec<&'static str>,
        failing: bool,
        calls: Mutex<usize>,
    }

    impl StubRunner {
        /// A runner with a session for each of `labels`.
        fn with(labels: &[&'static str]) -> StubRunner {
            StubRunner {
                labels: labels.to_vec(),
                ..StubRunner::default()
            }
        }

        /// A runner that fails every call.
        fn failing() -> StubRunner {
            StubRunner {
                failing: true,
                ..StubRunner::default()
            }
        }

        fn calls(&self) -> usize {
            *self.calls.lock().unwrap()
        }
    }

    impl Runner for StubRunner {
        fn run(&self, program: &str, args: &[String]) -> Result<String, String> {
            *self.calls.lock().unwrap() += 1;

            if self.failing {
                return Err(format!("Cannot run {program}: not found"));
            }

            assert_eq!(program, "rex");
            assert_eq!(args[..3], ["api", "call", "session.list"]);

            let sessions: Vec<_> = self
                .labels
                .iter()
                .zip(1..)
                .map(|(label, id)| json!({ "session_id": id, "label": label }))
                .collect();

            Ok(json!({ "sessions": sessions }).to_string())
        }
    }

    /// The main checkout `o/r` at `MAIN` with a linked worktree `/w/{branch}` on each of `branches`.
    fn repo(branches: &[&str]) -> Repo {
        Repo {
            org: "o".to_string(),
            repo: "r".to_string(),
            path: MAIN.to_string(),
            name: None,
            error: None,
            worktrees: branches
                .iter()
                .map(|branch| Worktree {
                    path: format!("/w/{branch}"),
                    branch: Some(branch.to_string()),
                    head: None,
                })
                .collect(),
        }
    }

    /// The open PR `number` by `author` on `branch`.
    fn pr(number: u64, author: &str, branch: &str) -> Pr {
        Pr {
            number,
            title: format!("PR {number}"),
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

    /// The stats of `/w/{branch}` with the title `title`.
    fn stats(branch: &str, title: &str) -> WorktreeStats {
        WorktreeStats {
            path: format!("/w/{branch}"),
            title: Some(title.to_string()),
            ..WorktreeStats::default()
        }
    }

    /// The marks with the review mark of the PR `number` in `/w/{branch}`.
    fn review_mark(branch: &str, number: u64) -> Marks {
        Marks {
            notifications: vec![Mark {
                repo: MAIN.to_string(),
                number,
                worktree: format!("/w/{branch}"),
            }],
            own: vec![],
        }
    }

    /// The calls of a cycle that reads the cache, or lists the PRs when `list`.
    fn cycle_calls(list: bool) -> Vec<String> {
        let prs = if list { "list" } else { "cached" };

        vec![
            "repos".to_string(),
            format!("{prs} {MAIN}"),
            "marks".to_string(),
        ]
    }

    /// The board of `snapshot`, which must have one.
    fn board(snapshot: &Snapshot) -> &Board {
        snapshot.board.as_ref().expect("a board")
    }

    /// The worktree path, PR number and mark of each of `rows`.
    fn summary(rows: &[Row]) -> Vec<(String, Option<u64>, bool)> {
        rows.iter()
            .map(|row| {
                let number = row.pr.as_ref().map(|pr| pr.number);
                (row.worktree.clone(), number, row.marked)
            })
            .collect()
    }

    /// A stub with the worktrees `/w/a` and `/w/f`, alice's PR 1 on `f` and its review mark.
    fn populated() -> StubApi {
        let api = StubApi::default();

        api.set(|server| {
            server.repos = vec![repo(&["a", "f"])];
            server.listed = vec![pr(1, "alice", "f")];
            server.marks = review_mark("f", 1);
        });

        api
    }

    /// The calls of a cycle that finds no cached PRs and lists them.
    fn uncached_calls() -> Vec<String> {
        vec![
            "repos".to_string(),
            format!("cached {MAIN}"),
            format!("list {MAIN}"),
            "marks".to_string(),
        ]
    }

    #[test]
    fn the_first_cycle_reads_the_cache_and_lists_prs_after_five_minutes() {
        let api = populated();
        api.set(|server| server.cached = Some(vec![pr(1, "alice", "f")]));
        let mut poller = Poller::new(USER.to_string());
        let runner = StubRunner::default();
        let start = Instant::now();

        let first = poller.cycle(&api, &runner, start, false);

        assert_eq!(api.take_calls(), cycle_calls(false));
        assert_eq!(first.error, None);
        assert_eq!(
            summary(&board(&first).reviews),
            vec![("/w/f".to_string(), Some(1), true)]
        );

        poller.cycle(&api, &runner, start + PRS_EVERY - POLL_EVERY, false);

        assert_eq!(api.take_calls(), cycle_calls(false));

        poller.cycle(&api, &runner, start + PRS_EVERY, false);

        assert_eq!(api.take_calls(), cycle_calls(true));
    }

    #[test]
    fn the_first_cycle_lists_prs_when_the_cache_is_empty() {
        let api = populated();
        let mut poller = Poller::new(USER.to_string());
        let runner = StubRunner::default();
        let start = Instant::now();

        let first = poller.cycle(&api, &runner, start, false);

        assert_eq!(api.take_calls(), uncached_calls());
        assert_eq!(first.error, None);
        assert_eq!(
            summary(&board(&first).mine),
            vec![("/w/a".to_string(), None, false)]
        );
        assert_eq!(
            summary(&board(&first).reviews),
            vec![("/w/f".to_string(), Some(1), true)]
        );

        api.set(|server| server.cached = Some(vec![pr(2, "alice", "f")]));

        let second = poller.cycle(&api, &runner, start + POLL_EVERY, false);

        assert_eq!(api.take_calls(), cycle_calls(false));
        assert_eq!(
            summary(&board(&second).reviews),
            vec![("/w/f".to_string(), Some(2), false)]
        );

        poller.cycle(&api, &runner, start + PRS_EVERY - POLL_EVERY, false);

        assert_eq!(api.take_calls(), cycle_calls(false));
    }

    #[test]
    fn a_null_cache_or_force_or_five_minutes_lists_prs() {
        let api = populated();
        let mut poller = Poller::new(USER.to_string());
        let runner = StubRunner::default();
        let start = Instant::now();

        poller.cycle(&api, &runner, start, false);
        api.take_calls();

        api.set(|server| server.cached = None);
        poller.cycle(&api, &runner, start + POLL_EVERY, false);

        assert_eq!(
            api.take_calls(),
            vec![
                "repos".to_string(),
                format!("cached {MAIN}"),
                format!("list {MAIN}"),
                "marks".to_string(),
            ]
        );

        let forced = start + 2 * POLL_EVERY;
        poller.cycle(&api, &runner, forced, true);

        assert_eq!(api.take_calls(), cycle_calls(true));

        poller.cycle(&api, &runner, forced + PRS_EVERY - POLL_EVERY, false);

        assert_eq!(api.take_calls(), cycle_calls(false));

        poller.cycle(&api, &runner, forced + PRS_EVERY, false);

        assert_eq!(api.take_calls(), cycle_calls(true));
    }

    #[test]
    fn a_failed_listing_reads_only_the_cache_until_five_minutes_pass() {
        let api = populated();
        let mut poller = Poller::new(USER.to_string());
        let runner = StubRunner::default();
        let start = Instant::now();

        api.set(|server| server.list_error = Some("not logged in".to_string()));

        let failed = poller.cycle(&api, &runner, start, false);

        assert_eq!(api.take_calls(), uncached_calls());
        assert_eq!(failed.error.as_deref(), Some("o/r: not logged in"));

        for after in [
            POLL_EVERY,
            2 * POLL_EVERY,
            3 * POLL_EVERY,
            PRS_EVERY - POLL_EVERY,
        ] {
            poller.cycle(&api, &runner, start + after, false);

            assert_eq!(api.take_calls(), cycle_calls(false));
        }

        let relisted = poller.cycle(&api, &runner, start + PRS_EVERY, false);

        assert_eq!(api.take_calls(), cycle_calls(true));
        assert_eq!(relisted.error.as_deref(), Some("o/r: not logged in"));

        poller.cycle(&api, &runner, start + PRS_EVERY + POLL_EVERY, false);

        assert_eq!(api.take_calls(), cycle_calls(false));
    }

    #[test]
    fn a_null_cache_after_a_failed_listing_keeps_the_last_prs() {
        let api = populated();
        let mut poller = Poller::new(USER.to_string());
        let runner = StubRunner::default();
        let start = Instant::now();

        let before = poller.cycle(&api, &runner, start, false);
        api.take_calls();

        api.set(|server| {
            server.cached = None;
            server.list_error = Some("not logged in".to_string());
        });

        let failed = poller.cycle(&api, &runner, start + POLL_EVERY, false);

        assert_eq!(
            api.take_calls(),
            vec![
                "repos".to_string(),
                format!("cached {MAIN}"),
                format!("list {MAIN}"),
                "marks".to_string(),
            ]
        );
        assert_eq!(failed.board, before.board);
        assert_eq!(failed.error.as_deref(), Some("o/r: not logged in"));

        let later = poller.cycle(&api, &runner, start + 2 * POLL_EVERY, false);

        assert_eq!(api.take_calls(), cycle_calls(false));
        assert_eq!(later.board, before.board);
    }

    #[test]
    fn an_unreachable_server_keeps_the_last_board_and_reports_it() {
        let api = populated();
        let mut poller = Poller::new(USER.to_string());
        let runner = StubRunner::default();
        let start = Instant::now();

        let before = poller.cycle(&api, &runner, start, false);
        api.take_calls();

        api.set(|server| server.down = true);

        let during = poller.cycle(&api, &runner, start + POLL_EVERY, false);

        assert_eq!(api.take_calls(), cycle_calls(false));
        assert_eq!(during.board, before.board);
        assert_eq!(during.error.as_deref(), Some(UNREACHABLE));

        let later = poller.cycle(&api, &runner, start + PRS_EVERY, false);

        assert_eq!(api.take_calls(), cycle_calls(true));
        assert_eq!(later.board, before.board);
        assert_eq!(later.error.as_deref(), Some(UNREACHABLE));

        api.set(|server| server.down = false);

        let back = poller.cycle(&api, &runner, start + PRS_EVERY + POLL_EVERY, false);

        assert_eq!(api.take_calls(), cycle_calls(true));
        assert_eq!(back.board, before.board);
        assert_eq!(back.error, None);
    }

    #[test]
    fn a_successful_cycle_clears_the_error() {
        let api = populated();
        let mut poller = Poller::new(USER.to_string());
        let runner = StubRunner::default();
        let start = Instant::now();

        poller.cycle(&api, &runner, start, false);

        api.set(|server| server.down = true);
        poller.cycle(&api, &runner, start + POLL_EVERY, false);

        api.set(|server| {
            server.down = false;
            server.repos = vec![repo(&["a", "b", "f"])];
            server.cached = None;
            server.marks = Marks::default();
        });
        api.take_calls();

        let after = poller.cycle(&api, &runner, start + 2 * POLL_EVERY, false);

        assert_eq!(after.error, None);
        assert_eq!(
            api.take_calls(),
            vec![
                "repos".to_string(),
                format!("cached {MAIN}"),
                format!("list {MAIN}"),
                "marks".to_string(),
            ]
        );
        assert_eq!(
            summary(&board(&after).mine),
            vec![
                ("/w/a".to_string(), None, false),
                ("/w/b".to_string(), None, false),
            ]
        );
        assert_eq!(
            summary(&board(&after).reviews),
            vec![("/w/f".to_string(), Some(1), false)]
        );
    }

    #[test]
    fn reply_errors_are_reported_and_keep_the_last_values() {
        let api = populated();
        let mut poller = Poller::new(USER.to_string());
        let runner = StubRunner::default();
        let start = Instant::now();

        let before = poller.cycle(&api, &runner, start, false);

        api.set(|server| server.list_error = Some("not logged in".to_string()));

        let failed_listing = poller.cycle(&api, &runner, start, true);

        assert_eq!(failed_listing.board, before.board);
        assert_eq!(failed_listing.error.as_deref(), Some("o/r: not logged in"));

        api.set(|server| server.repos_error = Some("bad config".to_string()));

        let failed_repos = poller.cycle(&api, &runner, start, false);

        assert_eq!(failed_repos.board, before.board);
        assert_eq!(failed_repos.error.as_deref(), Some("bad config"));
    }

    #[test]
    fn the_board_leaves_out_the_worktrees_in_temp_folders() {
        let api = populated();
        let mut poller = Poller::new(USER.to_string());
        let runner = StubRunner::default();

        api.set(|server| {
            server.repos[0].worktrees.push(Worktree {
                path: "/private/var/folders/xy/T/agent/r".to_string(),
                branch: Some("worktree-agent".to_string()),
                head: None,
            });
        });

        let snapshot = poller.cycle(&api, &runner, Instant::now(), false);

        assert_eq!(
            summary(&board(&snapshot).mine),
            vec![("/w/a".to_string(), None, false)]
        );
        assert_eq!(
            summary(&board(&snapshot).reviews),
            vec![("/w/f".to_string(), Some(1), true)]
        );
    }

    #[test]
    fn a_repo_that_cannot_list_its_worktrees_is_reported_and_not_polled_for_prs() {
        let api = populated();
        let mut poller = Poller::new(USER.to_string());
        let runner = StubRunner::default();

        api.set(|server| server.repos[0].error = Some("not a git repository".to_string()));

        let snapshot = poller.cycle(&api, &runner, Instant::now(), false);

        assert_eq!(api.take_calls(), vec!["repos", "marks"]);
        assert_eq!(snapshot.board, Some(Board::default()));
        assert_eq!(snapshot.error.as_deref(), Some("o/r: not a git repository"));
    }

    #[test]
    fn there_is_no_board_before_the_first_good_repos_reply() {
        let api = populated();
        let mut poller = Poller::new(USER.to_string());
        let runner = StubRunner::default();
        let start = Instant::now();

        api.set(|server| server.down = true);

        let down = poller.cycle(&api, &runner, start, false);

        assert_eq!(down.board, None);
        assert_eq!(down.error.as_deref(), Some(UNREACHABLE));

        api.set(|server| {
            server.down = false;
            server.repos_error = Some("bad config".to_string());
        });

        let invalid = poller.cycle(&api, &runner, start + POLL_EVERY, false);

        assert_eq!(invalid.board, None);
        assert_eq!(invalid.error.as_deref(), Some("bad config"));

        api.set(|server| server.repos_error = None);

        let up = poller.cycle(&api, &runner, start + 2 * POLL_EVERY, false);

        assert_eq!(up.error, None);
        assert_eq!(
            summary(&board(&up).mine),
            vec![("/w/a".to_string(), None, false)]
        );
    }

    #[test]
    fn stats_are_read_on_the_first_cycle_on_force_and_every_30_seconds() {
        let api = populated();
        let mut poller = Poller::new(USER.to_string());
        let runner = StubRunner::default();
        let start = Instant::now();

        for (after, force, read) in [
            (Duration::ZERO, false, true),
            (POLL_EVERY, false, false),
            (STATS_EVERY, false, true),
            (STATS_EVERY + Duration::from_secs(1), true, true),
        ] {
            poller.cycle(&api, &runner, start + after, force);

            let expected = if read { vec![MAIN.to_string()] } else { vec![] };

            assert_eq!(api.take_stats_calls(), expected, "{after:?}");
        }
    }

    #[test]
    fn github_is_fetched_once_then_read_from_the_cache_until_force() {
        let api = populated();
        api.set(|server| {
            server.github = RepoGithub {
                name: Some("r".to_string()),
                version: Some("v1".to_string()),
            };
        });
        let mut poller = Poller::new(USER.to_string());
        let runner = StubRunner::default();
        let start = Instant::now();

        let version = |snapshot: &Snapshot| board(snapshot).repos[0].version.clone();
        let cached = format!("cached {MAIN}");
        let fetch = format!("fetch {MAIN}");

        let first = poller.cycle(&api, &runner, start, false);

        assert_eq!(api.take_github_calls(), vec![cached.clone(), fetch.clone()]);
        assert_eq!(version(&first), Some("v1".to_string()));

        poller.cycle(&api, &runner, start + POLL_EVERY, false);

        assert!(api.take_github_calls().is_empty());

        api.set(|server| server.github_cached = None);
        let uncached = poller.cycle(&api, &runner, start + STATS_EVERY, false);

        assert_eq!(api.take_github_calls(), vec![cached]);
        assert_eq!(version(&uncached), Some("v1".to_string()));

        api.set(|server| server.github.version = Some("v2".to_string()));
        let forced = poller.cycle(&api, &runner, start + STATS_EVERY, true);

        assert_eq!(api.take_github_calls(), vec![fetch]);
        assert_eq!(version(&forced), Some("v2".to_string()));
    }

    #[test]
    fn a_failed_stats_read_keeps_the_last_stats_and_sets_no_error() {
        let api = populated();
        api.set(|server| server.stats = vec![stats("a", "feat: a")]);
        let mut poller = Poller::new(USER.to_string());
        let runner = StubRunner::default();
        let start = Instant::now();

        let before = poller.cycle(&api, &runner, start, false);

        assert_eq!(board(&before).mine[0].stats, Some(stats("a", "feat: a")));

        api.set(|server| {
            server.stats = vec![stats("a", "feat: changed")];
            server.stats_error = Some("boom".to_string());
        });
        api.take_stats_calls();

        let failed = poller.cycle(&api, &runner, start + STATS_EVERY, false);

        assert_eq!(api.take_stats_calls(), vec![MAIN.to_string()]);
        assert_eq!(failed.error, None);
        assert_eq!(board(&failed).mine[0].stats, Some(stats("a", "feat: a")));
        assert_eq!(failed.board, before.board);
    }

    #[test]
    fn rex_runs_every_cycle_and_a_failure_sets_no_error() {
        let api = populated();
        let mut poller = Poller::new(USER.to_string());
        let runner = StubRunner::with(&["me@o/r/a", "alice@o/r/f"]);
        let start = Instant::now();

        let rex_marks = |snapshot: &Snapshot| -> Vec<(String, bool)> {
            let board = board(snapshot);

            board
                .mine
                .iter()
                .chain(&board.reviews)
                .map(|row| (row.worktree.clone(), row.rex))
                .collect()
        };

        let first = poller.cycle(&api, &runner, start, false);

        assert_eq!(runner.calls(), 1);
        assert_eq!(first.error, None);
        assert_eq!(
            rex_marks(&first),
            vec![("/w/a".to_string(), true), ("/w/f".to_string(), true)]
        );

        poller.cycle(&api, &runner, start + POLL_EVERY, false);

        assert_eq!(runner.calls(), 2);

        let failing = StubRunner::failing();

        let failed = poller.cycle(&api, &failing, start + 2 * POLL_EVERY, false);

        assert_eq!(failing.calls(), 1);
        assert_eq!(failed.error, None);
        assert_eq!(
            rex_marks(&failed),
            vec![("/w/a".to_string(), false), ("/w/f".to_string(), false)]
        );
    }
}
