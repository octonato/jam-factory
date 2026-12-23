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

//! Explicit GitHub refreshes and their worker guard.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use crate::client::Api;

/// Lists the PRs and fetches the GitHub data of each main in order, and gives the first error.
pub fn refresh(api: &dyn Api, mains: &[String]) -> Option<String> {
    let mut first = None;

    for main in mains {
        let error = match api.prs(main, false) {
            Ok(reply) => reply.error.map(|error| format!("{main}: {error}")),
            Err(error) => Some(error),
        };
        first = first.or(error);

        let error = match api.github(main, false) {
            Ok(github) => github
                .and_then(|github| github.error)
                .map(|error| format!("{main}: {error}")),
            Err(error) => Some(error),
        };
        first = first.or(error);
    }

    first
}

/// Runs at most one refresh at a time.
#[derive(Clone, Default)]
pub struct Refresher {
    running: Arc<AtomicBool>,
}

impl Refresher {
    /// Starts `job` on its own thread unless a refresh runs, and gives whether it started.
    pub fn start(&self, job: impl FnOnce() + Send + 'static) -> bool {
        if self
            .running
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return false;
        }

        let running = Arc::clone(&self.running);
        thread::spawn(move || {
            let _guard = Running(running);
            job();
        });

        true
    }
}

struct Running(Arc<AtomicBool>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Mutex, mpsc};
    use std::time::{Duration, Instant};

    use super::*;
    use crate::client::{Api, Page};
    use crate::model::{Issue, Marks, PrsReply, RepoGithub, ReposReply, WorktreeStats};

    #[derive(Default)]
    struct StubApi {
        calls: Mutex<Vec<String>>,
        failures: HashMap<String, String>,
        pr_errors: HashMap<String, String>,
        github_errors: HashMap<String, String>,
    }

    impl Api for StubApi {
        fn prs(&self, main: &str, cached: bool) -> Result<PrsReply, String> {
            assert!(!cached);
            let call = format!("list {main}");
            self.calls.lock().unwrap().push(call.clone());
            match self.failures.get(&call) {
                Some(error) => Err(error.clone()),
                None => Ok(PrsReply {
                    prs: Some(Vec::new()),
                    error: self.pr_errors.get(main).cloned(),
                }),
            }
        }
        fn github(&self, main: &str, cached: bool) -> Result<Option<RepoGithub>, String> {
            assert!(!cached);
            let call = format!("fetch {main}");
            self.calls.lock().unwrap().push(call.clone());
            match self.failures.get(&call) {
                Some(error) => Err(error.clone()),
                None => Ok(Some(RepoGithub {
                    error: self.github_errors.get(main).cloned(),
                    ..RepoGithub::default()
                })),
            }
        }
        fn repos(&self) -> Result<ReposReply, String> {
            unreachable!()
        }
        fn issues(&self, _: &str) -> Result<Vec<Issue>, String> {
            unreachable!()
        }
        fn marks(&self) -> Result<Marks, String> {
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

    fn mains() -> Vec<String> {
        vec!["/a".to_string(), "/b".to_string()]
    }

    #[test]
    fn refresh_lists_and_fetches_each_main_in_order() {
        let api = StubApi::default();
        assert_eq!(refresh(&api, &mains()), None);
        assert_eq!(
            *api.calls.lock().unwrap(),
            ["list /a", "fetch /a", "list /b", "fetch /b"]
        );
    }

    #[test]
    fn refresh_gives_the_first_error_and_finishes_every_repo() {
        let api = StubApi {
            pr_errors: HashMap::from([("/a".to_string(), "not logged in".to_string())]),
            failures: HashMap::from([("fetch /a".to_string(), "unreachable".to_string())]),
            ..StubApi::default()
        };
        assert_eq!(
            refresh(&api, &mains()).as_deref(),
            Some("/a: not logged in")
        );
        assert_eq!(api.calls.lock().unwrap().len(), 4);
    }

    #[test]
    fn refresh_reports_transport_and_github_reply_errors() {
        for call in ["list /a", "fetch /a"] {
            let api = StubApi {
                failures: HashMap::from([(call.to_string(), "server down".to_string())]),
                ..StubApi::default()
            };
            assert_eq!(refresh(&api, &mains()).as_deref(), Some("server down"));
        }
        let api = StubApi {
            github_errors: HashMap::from([("/a".to_string(), "graphql down".to_string())]),
            ..StubApi::default()
        };
        assert_eq!(refresh(&api, &mains()).as_deref(), Some("/a: graphql down"));
    }

    #[test]
    fn a_second_start_while_running_does_not_start() {
        let refresher = Refresher::default();
        let (release, blocker) = mpsc::channel();
        let (started, running) = mpsc::channel();
        assert!(refresher.start(move || {
            started.send(()).unwrap();
            blocker.recv().unwrap();
        }));
        running.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(
            !refresher
                .clone()
                .start(|| panic!("a second refresh started"))
        );
        release.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while refresher.running.load(Ordering::Acquire) {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        let calls = std::sync::Arc::new(AtomicUsize::new(0));
        let done = std::sync::Arc::clone(&calls);
        assert!(refresher.start(move || {
            done.fetch_add(1, Ordering::SeqCst);
        }));
        while calls.load(Ordering::SeqCst) == 0 {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
    }
}
