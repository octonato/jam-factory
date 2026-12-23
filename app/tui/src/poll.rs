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

//! The cache cycle that reads the local board data, the Rex session labels and the agent states.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use crate::agents;
use crate::client::Api;
use crate::feed::Update;
use crate::model::Repo;
use crate::rex;
use crate::runner::Runner;
use crate::stats::StatsRequest;

/// The time between two cache cycles.
pub const POLL_EVERY: Duration = Duration::from_secs(5);

/// Runs one cache cycle and sends each reply as an update.
pub fn cycle(
    api: &dyn Api,
    runner: &dyn Runner,
    updates: &Sender<Update>,
    stats: &Sender<StatsRequest>,
) {
    let _ = cache_cycle(api, runner, updates, stats);
}

/// Runs a cycle at start, every `POLL_EVERY` and on each request until a channel closes.
pub fn poll(
    api: &dyn Api,
    runner: &dyn Runner,
    requests: &Receiver<()>,
    updates: &Sender<Update>,
    stats: &Sender<StatsRequest>,
) {
    loop {
        if cache_cycle(api, runner, updates, stats).is_err() {
            return;
        }

        match requests.recv_timeout(POLL_EVERY) {
            Ok(()) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn cache_cycle(
    api: &dyn Api,
    runner: &dyn Runner,
    updates: &Sender<Update>,
    stats: &Sender<StatsRequest>,
) -> Result<(), ()> {
    let mut errors = Vec::new();
    let repos = api.repos().and_then(|reply| match reply.error {
        Some(error) => Err(error),
        None => Ok(reply
            .repos
            .into_iter()
            .map(Repo::without_temp_worktrees)
            .collect::<Vec<_>>()),
    });
    let (repos, worktrees) = match repos {
        Ok(repos) => {
            updates.send(Update::Repos(repos.clone())).map_err(|_| ())?;

            let worktrees: Vec<String> = repos
                .iter()
                .filter(|repo| repo.error.is_none())
                .flat_map(|repo| {
                    repo.worktrees
                        .iter()
                        .filter(|worktree| worktree.path != repo.path)
                })
                .map(|worktree| worktree.path.clone())
                .collect();
            stats
                .send(StatsRequest::Worktrees(worktrees.clone()))
                .map_err(|_| ())?;

            (repos, worktrees)
        }
        Err(error) => {
            errors.push(error);
            (Vec::new(), Vec::new())
        }
    };

    errors.extend(
        repos
            .iter()
            .filter_map(|repo| repo.error.as_ref().map(|error| named(repo, error))),
    );

    for repo in repos.iter().filter(|repo| repo.error.is_none()) {
        match api.prs(&repo.path, true) {
            Ok(reply) => match reply.error {
                Some(error) => errors.push(named(repo, &error)),
                None => {
                    if let Some(prs) = reply.prs {
                        updates
                            .send(Update::Prs {
                                main: repo.path.clone(),
                                prs,
                            })
                            .map_err(|_| ())?;
                    }
                }
            },
            Err(error) => errors.push(error),
        }

        match api.github(&repo.path, true) {
            Ok(Some(github)) => {
                if let Some(error) = &github.error {
                    errors.push(named(repo, error));
                }

                updates
                    .send(Update::Github {
                        main: repo.path.clone(),
                        github,
                    })
                    .map_err(|_| ())?;
            }
            Ok(None) => {}
            Err(error) => errors.push(error),
        }
    }

    match api.marks() {
        Ok(marks) => updates.send(Update::Marks(marks)).map_err(|_| ())?,
        Err(error) => errors.push(error),
    }

    updates
        .send(Update::Rex(rex::session_labels(runner).unwrap_or_default()))
        .map_err(|_| ())?;
    updates
        .send(Update::Agents(agents::agent_states(&worktrees)))
        .map_err(|_| ())?;
    updates
        .send(Update::Error(errors.into_iter().next()))
        .map_err(|_| ())
}

fn named(repo: &Repo, error: &str) -> String {
    format!("{}/{}: {error}", repo.org, repo.repo)
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};
    use std::fs;
    use std::sync::mpsc::{self, Receiver};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::Duration;

    use serde_json::json;
    use tempfile::TempDir;

    use super::*;
    use crate::agents::AgentState;
    use crate::client::{Api, Page};
    use crate::feed::{Feed, Update};
    use crate::model::{
        Ci, Issue, Mark, Marks, Pr, PrsReply, Repo, RepoGithub, ReposReply, Review, Worktree,
        WorktreeStats,
    };
    use crate::runner::Runner;
    use crate::stats::StatsRequest;

    const USER: &str = "me";
    const UNREACHABLE: &str = "jam-factory-server not reachable on port 9";
    const WAIT: Duration = Duration::from_secs(5);

    #[derive(Default)]
    struct Server {
        down: bool,
        repos: Vec<Repo>,
        config_error: Option<String>,
        prs: Option<Vec<Pr>>,
        prs_error: Option<String>,
        prs_failure: Option<String>,
        github: Option<RepoGithub>,
        github_failure: Option<String>,
        marks: Marks,
        marks_failure: Option<String>,
        calls: Vec<String>,
    }

    #[derive(Default)]
    struct StubApi(Mutex<Server>);

    impl StubApi {
        fn set(&self, change: impl FnOnce(&mut Server)) {
            change(&mut self.0.lock().unwrap());
        }

        fn calls(&self) -> Vec<String> {
            std::mem::take(&mut self.0.lock().unwrap().calls)
        }

        fn read<T>(
            &self,
            call: String,
            reply: impl FnOnce(&Server) -> Result<T, String>,
        ) -> Result<T, String> {
            let mut server = self.0.lock().unwrap();
            server.calls.push(call);

            if server.down {
                Err(UNREACHABLE.to_string())
            } else {
                reply(&server)
            }
        }
    }

    impl Api for StubApi {
        fn repos(&self) -> Result<ReposReply, String> {
            self.read("repos".to_string(), |s| {
                Ok(ReposReply {
                    error: s.config_error.clone(),
                    repos: s.repos.clone(),
                })
            })
        }

        fn prs(&self, main: &str, cached: bool) -> Result<PrsReply, String> {
            let call = if cached { "cached-prs" } else { "list" };
            self.read(format!("{call} {main}"), |s| match &s.prs_failure {
                Some(error) => Err(error.clone()),
                None => Ok(PrsReply {
                    error: s.prs_error.clone(),
                    prs: s.prs.clone(),
                }),
            })
        }

        fn github(&self, main: &str, cached: bool) -> Result<Option<RepoGithub>, String> {
            let call = if cached { "cached-github" } else { "fetch" };
            self.read(format!("{call} {main}"), |s| match &s.github_failure {
                Some(error) => Err(error.clone()),
                None => Ok(s.github.clone()),
            })
        }

        fn marks(&self) -> Result<Marks, String> {
            self.read("marks".to_string(), |s| match &s.marks_failure {
                Some(error) => Err(error.clone()),
                None => Ok(s.marks.clone()),
            })
        }

        fn issues(&self, _: &str) -> Result<Vec<Issue>, String> {
            unreachable!()
        }
        fn worktree_stats(&self, _: &str) -> Result<WorktreeStats, String> {
            unreachable!()
        }
        fn checkout(&self, _: &str, _: u64) -> Result<String, String> {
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

    #[derive(Default)]
    struct StubRunner {
        labels: Vec<&'static str>,
        failing: bool,
        calls: Mutex<Vec<String>>,
    }

    impl StubRunner {
        /// Takes the Rex API methods called so far, in order.
        fn calls(&self) -> Vec<String> {
            std::mem::take(&mut self.calls.lock().unwrap())
        }
    }

    impl Runner for StubRunner {
        fn run(&self, program: &str, args: &[String]) -> Result<String, String> {
            assert_eq!(program, "rex");
            assert_eq!(args[..2], ["api", "call"]);

            let method = args[2].as_str();
            self.calls.lock().unwrap().push(method.to_string());

            if self.failing {
                return Err("rex not found".to_string());
            }

            assert_eq!(method, "session.list");

            let sessions: Vec<_> = self
                .labels
                .iter()
                .enumerate()
                .map(|(id, label)| json!({ "session_id": id, "label": label }))
                .collect();

            Ok(json!({ "sessions": sessions }).to_string())
        }

        fn run_in(
            &self,
            _folder: &str,
            _program: &str,
            _args: &[String],
        ) -> Result<String, String> {
            unreachable!("the poll never runs in a folder")
        }
    }

    fn repo() -> Repo {
        Repo {
            org: "o".to_string(),
            repo: "r".to_string(),
            path: "/m".to_string(),
            github: "o/r".to_string(),
            name: None,
            error: None,
            worktrees: ["/m", "/w/a", "/w/f"]
                .into_iter()
                .map(|path| Worktree {
                    path: path.to_string(),
                    branch: Some(path.rsplit('/').next().unwrap().to_string()),
                    head: None,
                    parent: None,
                })
                .collect(),
        }
    }

    fn populated() -> StubApi {
        let api = StubApi::default();
        api.set(|s| {
            s.repos = vec![repo()];
            s.prs = Some(vec![Pr {
                number: 7,
                title: "Feat".to_string(),
                author: "alice".to_string(),
                branch: "f".to_string(),
                draft: false,
                ci: Ci::Passing,
                review: Review::Approved,
                additions: 3,
                deletions: 1,
                review_requested: true,
            }]);
            s.github = Some(RepoGithub {
                name: Some("Project".to_string()),
                version: Some("v2".to_string()),
                error: None,
            });
            s.marks.notifications = vec![Mark {
                repo: "/m".to_string(),
                number: 7,
                worktree: "/w/f".to_string(),
            }];
        });
        api
    }

    fn read_cycle(api: &dyn Api, runner: &dyn Runner) -> (Vec<Update>, Vec<StatsRequest>) {
        let (sender, updates) = mpsc::channel();
        let (stats, requests) = mpsc::channel();
        cycle(api, runner, &sender, &stats);
        (updates.try_iter().collect(), requests.try_iter().collect())
    }

    fn apply(feed: &mut Feed, updates: Vec<Update>) -> Option<String> {
        let mut error = None;
        for update in updates {
            match update {
                Update::Error(value) => error = value,
                update => feed.apply(update),
            }
        }
        error
    }

    #[test]
    fn a_cycle_calls_only_cached_and_local_routes() {
        let api = populated();
        let runner = StubRunner::default();
        for _ in 0..3 {
            read_cycle(&api, &runner);
            assert_eq!(
                api.calls(),
                ["repos", "cached-prs /m", "cached-github /m", "marks"]
            );
            assert_eq!(runner.calls(), ["session.list"]);
        }
    }

    #[test]
    fn the_repos_update_comes_first_and_the_error_last() {
        let (updates, stats) = read_cycle(&populated(), &StubRunner::default());
        assert!(matches!(updates.first(), Some(Update::Repos(_))));
        assert_eq!(updates.last(), Some(&Update::Error(None)));
        assert_eq!(stats.len(), 1);
        assert!(matches!(&stats[0], StatsRequest::Worktrees(paths) if paths == &["/w/a", "/w/f"]));
        assert!(matches!(&updates[1], Update::Prs { main, .. } if main == "/m"));
        assert!(matches!(&updates[2], Update::Github { main, .. } if main == "/m"));
        assert!(matches!(&updates[3], Update::Marks(_)));
        assert!(matches!(&updates[4], Update::Rex(_)));
        assert!(matches!(&updates[5], Update::Agents(_)));
    }

    #[test]
    fn a_down_server_sends_only_marks_rex_and_the_error() {
        let api = populated();
        api.set(|s| s.down = true);
        let (updates, stats) = read_cycle(&api, &StubRunner::default());
        assert_eq!(api.calls(), ["repos", "marks"]);
        assert_eq!(
            updates,
            vec![
                Update::Rex(HashSet::new()),
                Update::Agents(HashMap::new()),
                Update::Error(Some(UNREACHABLE.to_string()))
            ]
        );
        assert!(stats.is_empty());
    }

    #[test]
    fn the_worktrees_in_temp_folders_are_left_out() {
        let api = populated();
        api.set(|s| {
            s.repos[0].worktrees.push(Worktree {
                path: "/private/var/folders/xy/T/agent/r".to_string(),
                branch: Some("worktree-agent".to_string()),
                head: None,
                parent: None,
            });
        });
        let (updates, stats) = read_cycle(&api, &StubRunner::default());
        assert!(matches!(&updates[0], Update::Repos(repos) if repos == &[repo()]));
        assert!(matches!(&stats[0], StatsRequest::Worktrees(paths) if paths == &["/w/a", "/w/f"]));
    }

    #[test]
    fn a_repo_that_cannot_list_its_worktrees_gets_no_calls_and_reports_its_error() {
        let api = populated();
        api.set(|s| s.repos[0].error = Some("not a git repository".to_string()));
        let (updates, stats) = read_cycle(&api, &StubRunner::default());
        assert_eq!(api.calls(), ["repos", "marks"]);
        assert_eq!(
            updates.last(),
            Some(&Update::Error(Some(
                "o/r: not a git repository".to_string()
            )))
        );
        assert!(matches!(&stats[0], StatsRequest::Worktrees(paths) if paths.is_empty()));
    }

    #[test]
    fn an_empty_pr_cache_sends_no_prs_update() {
        let api = populated();
        api.set(|s| {
            s.prs = None;
            s.github = None;
        });
        let (updates, _) = read_cycle(&api, &StubRunner::default());
        assert!(
            !updates
                .iter()
                .any(|update| matches!(update, Update::Prs { .. } | Update::Github { .. }))
        );
        assert_eq!(
            api.calls(),
            ["repos", "cached-prs /m", "cached-github /m", "marks"]
        );
    }

    #[test]
    fn failed_calls_keep_the_last_values_and_a_good_cycle_clears_the_error() {
        let api = populated();
        let runner = StubRunner::default();
        let mut feed = Feed::default();
        assert_eq!(apply(&mut feed, read_cycle(&api, &runner).0), None);
        let before = feed.board(USER).unwrap();

        for failure in ["prs", "github", "marks", "repos", "config"] {
            api.set(|s| {
                s.prs_failure = (failure == "prs").then(|| "prs down".to_string());
                s.github_failure = (failure == "github").then(|| "github down".to_string());
                s.marks_failure = (failure == "marks").then(|| "marks down".to_string());
                s.down = failure == "repos";
                s.config_error = (failure == "config").then(|| "bad config".to_string());
            });
            assert!(apply(&mut feed, read_cycle(&api, &runner).0).is_some());
            assert_eq!(feed.board(USER), Some(before.clone()), "{failure}");
        }
        api.set(|s| {
            s.down = false;
            s.config_error = None;
        });
        assert_eq!(apply(&mut feed, read_cycle(&api, &runner).0), None);
        assert_eq!(feed.board(USER), Some(before));
    }

    #[test]
    fn reply_errors_preserve_the_cached_prs_and_github() {
        let api = populated();
        let mut feed = Feed::default();
        let runner = StubRunner::default();
        apply(&mut feed, read_cycle(&api, &runner).0);
        let before = feed.board(USER);
        api.set(|s| {
            s.prs = Some(Vec::new());
            s.prs_error = Some("not logged in".to_string());
        });
        assert_eq!(
            apply(&mut feed, read_cycle(&api, &runner).0).as_deref(),
            Some("o/r: not logged in")
        );
        assert_eq!(feed.board(USER), before);
        api.set(|s| {
            s.prs_error = None;
            s.prs = before.as_ref().map(|board| {
                board
                    .worktrees
                    .iter()
                    .filter_map(|row| row.pr.clone())
                    .collect()
            });
            s.github = Some(RepoGithub {
                error: Some("graphql down".to_string()),
                ..RepoGithub::default()
            });
        });
        assert_eq!(
            apply(&mut feed, read_cycle(&api, &runner).0).as_deref(),
            Some("o/r: graphql down")
        );
        assert_eq!(feed.board(USER), before);
    }

    #[test]
    fn a_failed_github_reply_publishes_retained_metadata_at_start() {
        let api = populated();
        api.set(|s| {
            s.github.as_mut().unwrap().error = Some("graphql down".to_string());
        });
        let mut feed = Feed::default();

        assert_eq!(
            apply(&mut feed, read_cycle(&api, &StubRunner::default()).0).as_deref(),
            Some("o/r: graphql down")
        );

        let board = feed.board(USER).unwrap();

        assert_eq!(board.repos[0].name, "Project");
        assert_eq!(board.repos[0].version.as_deref(), Some("v2"));
    }

    #[test]
    fn no_board_is_built_while_the_server_or_config_is_unavailable_at_start() {
        let api = populated();
        let runner = StubRunner::default();
        let mut feed = Feed::default();
        api.set(|s| s.down = true);
        assert_eq!(
            apply(&mut feed, read_cycle(&api, &runner).0).as_deref(),
            Some(UNREACHABLE)
        );
        assert_eq!(feed.board(USER), None);
        api.set(|s| {
            s.down = false;
            s.config_error = Some("bad config".to_string());
        });
        assert_eq!(
            apply(&mut feed, read_cycle(&api, &runner).0).as_deref(),
            Some("bad config")
        );
        assert_eq!(feed.board(USER), None);
        api.set(|s| s.config_error = None);
        assert_eq!(apply(&mut feed, read_cycle(&api, &runner).0), None);
        assert_eq!(feed.board(USER).unwrap().worktrees.len(), 2);
    }

    #[test]
    fn repo_errors_take_precedence_over_pr_and_marks_errors() {
        let api = populated();
        api.set(|s| {
            let mut broken = repo();
            broken.error = Some("not a git repository".to_string());
            s.repos.push(broken);
            s.prs_error = Some("prs failed".to_string());
            s.marks_failure = Some("marks failed".to_string());
        });
        assert_eq!(
            read_cycle(&api, &StubRunner::default()).0.last(),
            Some(&Update::Error(Some(
                "o/r: not a git repository".to_string()
            )))
        );
    }

    #[test]
    fn rex_runs_every_cycle_and_a_failure_clears_its_labels_without_an_error() {
        let api = populated();
        let runner = StubRunner {
            labels: vec!["me@o/r/a", "alice@o/r/f"],
            ..StubRunner::default()
        };
        let mut feed = Feed::default();
        for _ in 0..2 {
            assert_eq!(apply(&mut feed, read_cycle(&api, &runner).0), None);
            assert!(
                feed.board(USER)
                    .unwrap()
                    .worktrees
                    .iter()
                    .all(|row| row.rex)
            );
        }
        assert_eq!(runner.calls(), ["session.list"].repeat(2));
        let failed = StubRunner {
            failing: true,
            ..StubRunner::default()
        };
        assert_eq!(apply(&mut feed, read_cycle(&api, &failed).0), None);
        assert!(
            feed.board(USER)
                .unwrap()
                .worktrees
                .iter()
                .all(|row| !row.rex)
        );
    }

    /// A worktree folder outside the temp folders, holding one `working` agent state file.
    fn working_worktree() -> TempDir {
        let worktree = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let folder = worktree.path().join(".jam-factory/agents");

        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("s.json"),
            r#"{"state":"working","started":"2026-12-12T10:00:00Z","updated":"2026-12-12T10:00:00Z"}"#,
        )
        .unwrap();

        worktree
    }

    #[test]
    fn a_poll_sends_the_agent_states() {
        let worktree = working_worktree();
        let path = worktree.path().to_string_lossy().into_owned();

        let api = populated();
        api.set(|s| {
            s.repos[0].worktrees.push(Worktree {
                path: path.clone(),
                branch: Some("t".to_string()),
                head: None,
                parent: None,
            });
        });

        let (updates, _) = read_cycle(&api, &StubRunner::default());

        let working = HashMap::from([(path, vec![AgentState::Working])]);

        assert!(updates.contains(&Update::Agents(working)));
        assert_eq!(updates.last(), Some(&Update::Error(None)));
    }

    fn finish_cycle(updates: &Receiver<Update>) {
        loop {
            if matches!(updates.recv_timeout(WAIT).unwrap(), Update::Error(_)) {
                return;
            }
        }
    }

    #[test]
    fn poll_runs_at_start_and_on_request_and_stops_when_a_channel_closes() {
        let api = Arc::new(populated());
        let (requests, receiver) = mpsc::channel();
        let (sender, updates) = mpsc::channel();
        let (stats, _stats_requests) = mpsc::channel();
        let worker = thread::spawn({
            let api = Arc::clone(&api);
            move || {
                poll(
                    api.as_ref(),
                    &StubRunner::default(),
                    &receiver,
                    &sender,
                    &stats,
                )
            }
        });
        finish_cycle(&updates);
        assert_eq!(api.calls().len(), 4);
        requests.send(()).unwrap();
        finish_cycle(&updates);
        assert_eq!(api.calls().len(), 4);
        drop(updates);
        requests.send(()).unwrap();
        worker.join().unwrap();
    }
}
