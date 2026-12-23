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

//! The schedule and bounded readers of linked worktree stats.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::client::Api;
use crate::feed::Update;
use crate::model::WorktreeStats;

pub const STATS_EVERY: Duration = Duration::from_secs(30);
pub const READERS: usize = 4;

const RESULT_WAIT: Duration = Duration::from_millis(20);

#[derive(Debug)]
pub enum StatsRequest {
    /// The linked worktrees to read, from the latest repos reply.
    Worktrees(Vec<String>),
    /// Re-read every worktree now.
    ReadAll,
}

struct Worktree {
    path: String,
    last_read: Option<Instant>,
    in_flight: bool,
    read_again: bool,
}

impl Worktree {
    fn wait(&self, now: Instant) -> Duration {
        self.last_read.map_or(Duration::ZERO, |last_read| {
            (last_read + STATS_EVERY).saturating_duration_since(now)
        })
    }
}

/// The read schedule of the worktrees.
#[derive(Default)]
pub struct Schedule {
    worktrees: Vec<Worktree>,
}

impl Schedule {
    /// Keeps the listed worktrees and makes each new one due now.
    pub fn set_worktrees(&mut self, worktrees: Vec<String>) {
        let mut previous: HashMap<_, _> = std::mem::take(&mut self.worktrees)
            .into_iter()
            .map(|worktree| (worktree.path.clone(), worktree))
            .collect();
        let mut seen = HashSet::new();

        self.worktrees = worktrees
            .into_iter()
            .filter(|path| seen.insert(path.clone()))
            .map(|path| {
                previous.remove(&path).unwrap_or(Worktree {
                    path,
                    last_read: None,
                    in_flight: false,
                    read_again: false,
                })
            })
            .collect();
    }

    /// Makes every worktree due now or immediately after its current read.
    pub fn read_all(&mut self) {
        for worktree in &mut self.worktrees {
            worktree.last_read = None;
            worktree.read_again = worktree.in_flight;
        }
    }

    /// Takes up to `limit` due worktrees and marks their reads in flight.
    pub fn take_due(&mut self, now: Instant, limit: usize) -> Vec<String> {
        self.worktrees
            .iter_mut()
            .filter(|worktree| !worktree.in_flight && worktree.wait(now).is_zero())
            .take(limit)
            .map(|worktree| {
                worktree.in_flight = true;
                worktree.path.clone()
            })
            .collect()
    }

    /// Records a completed read and clears its in-flight state.
    pub fn done(&mut self, worktree: &str, now: Instant) {
        if let Some(worktree) = self
            .worktrees
            .iter_mut()
            .find(|entry| entry.path == worktree)
        {
            worktree.last_read = (!worktree.read_again).then_some(now);
            worktree.in_flight = false;
            worktree.read_again = false;
        }
    }

    /// The wait until the next worktree is due, excluding reads in flight.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        self.worktrees
            .iter()
            .filter(|worktree| !worktree.in_flight)
            .map(|worktree| worktree.wait(now))
            .min()
    }

    fn request(&mut self, request: StatsRequest) {
        match request {
            StatsRequest::Worktrees(worktrees) => self.set_worktrees(worktrees),
            StatsRequest::ReadAll => self.read_all(),
        }
    }
}

type ReadResult = (String, Result<WorktreeStats, String>);

/// Starts the stats thread and gives the sender of its requests.
pub fn spawn(api: Arc<dyn Api>, updates: Sender<Update>) -> Sender<StatsRequest> {
    let (sender, requests) = mpsc::channel();

    thread::spawn(move || {
        let (jobs, worktrees) = mpsc::channel::<String>();
        let worktrees = Arc::new(Mutex::new(worktrees));
        let (results, reads) = mpsc::channel();

        for _ in 0..READERS {
            let api = api.clone();
            let worktrees = worktrees.clone();
            let results = results.clone();

            thread::spawn(move || {
                loop {
                    let worktree = worktrees.lock().unwrap().recv();
                    let Ok(worktree) = worktree else {
                        return;
                    };
                    let result = api.worktree_stats(&worktree);

                    if results.send((worktree, result)).is_err() {
                        return;
                    }
                }
            });
        }

        drop(results);
        dispatch(requests, updates, jobs, reads);
    });

    sender
}

fn dispatch(
    requests: Receiver<StatsRequest>,
    updates: Sender<Update>,
    jobs: Sender<String>,
    reads: Receiver<ReadResult>,
) {
    let mut schedule = Schedule::default();
    let mut in_flight = 0;

    loop {
        loop {
            match requests.try_recv() {
                Ok(request) => schedule.request(request),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }

        for (worktree, result) in reads.try_iter() {
            in_flight -= 1;
            schedule.done(&worktree, Instant::now());

            if let Ok(stats) = result
                && updates.send(Update::Stats(stats)).is_err()
            {
                return;
            }
        }

        let now = Instant::now();

        for worktree in schedule.take_due(now, READERS - in_flight) {
            if jobs.send(worktree).is_err() {
                return;
            }

            in_flight += 1;
        }

        let wait = if in_flight == READERS {
            None
        } else {
            schedule.wait(now)
        };
        let wait = if in_flight > 0 {
            Some(wait.unwrap_or(RESULT_WAIT).min(RESULT_WAIT))
        } else {
            wait
        };
        let request = match wait {
            Some(wait) => match requests.recv_timeout(wait) {
                Ok(request) => Some(request),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match requests.recv() {
                Ok(request) => Some(request),
                Err(_) => return,
            },
        };

        if let Some(request) = request {
            schedule.request(request);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::client::{Api, Page};
    use crate::feed::Update;
    use crate::model::{Issue, Marks, PrsReply, RepoGithub, ReposReply, WorktreeStats};

    const WAIT: Duration = Duration::from_secs(5);

    fn paths(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| format!("/w/{name}")).collect()
    }

    #[test]
    fn new_worktrees_are_due_at_once() {
        let mut schedule = Schedule::default();
        schedule.set_worktrees(paths(&["a", "b"]));
        let now = Instant::now();

        assert_eq!(schedule.take_due(now, READERS), paths(&["a", "b"]));
        assert!(schedule.take_due(now, READERS).is_empty());
    }

    #[test]
    fn a_read_worktree_is_due_again_after_30_seconds() {
        let mut schedule = Schedule::default();
        schedule.set_worktrees(paths(&["a"]));
        let now = Instant::now();
        schedule.take_due(now, READERS);
        schedule.done("/w/a", now);

        assert!(
            schedule
                .take_due(now + STATS_EVERY - Duration::from_secs(1), READERS)
                .is_empty()
        );
        assert_eq!(schedule.take_due(now + STATS_EVERY, READERS), paths(&["a"]));
    }

    #[test]
    fn read_all_makes_every_worktree_due() {
        let mut schedule = Schedule::default();
        schedule.set_worktrees(paths(&["a", "b"]));
        let now = Instant::now();

        for path in schedule.take_due(now, READERS) {
            schedule.done(&path, now);
        }

        schedule.read_all();

        assert_eq!(schedule.take_due(now, READERS), paths(&["a", "b"]));
    }

    #[test]
    fn read_all_during_a_read_runs_again_after_it_finishes() {
        let mut schedule = Schedule::default();
        schedule.set_worktrees(paths(&["a"]));
        let now = Instant::now();
        schedule.take_due(now, READERS);
        schedule.read_all();

        assert!(schedule.take_due(now, READERS).is_empty());

        schedule.done("/w/a", now);

        assert_eq!(schedule.take_due(now, READERS), paths(&["a"]));
    }

    #[test]
    fn a_dropped_worktree_is_never_read() {
        let mut schedule = Schedule::default();
        schedule.set_worktrees(paths(&["a", "b"]));
        schedule.set_worktrees(paths(&["a"]));
        let now = Instant::now();

        assert_eq!(schedule.take_due(now, READERS), paths(&["a"]));

        schedule.done("/w/a", now);
        schedule.done("/w/b", now);
        schedule.read_all();

        assert_eq!(schedule.take_due(now + STATS_EVERY, READERS), paths(&["a"]));
    }

    #[test]
    fn take_due_respects_the_limit() {
        let mut schedule = Schedule::default();
        schedule.set_worktrees(paths(&["a", "b", "c", "d", "e", "f"]));
        let now = Instant::now();

        assert_eq!(
            schedule.take_due(now, READERS),
            paths(&["a", "b", "c", "d"])
        );
        assert_eq!(schedule.take_due(now, READERS), paths(&["e", "f"]));
    }

    #[test]
    fn new_repos_keep_the_read_time_of_existing_worktrees() {
        let mut schedule = Schedule::default();
        schedule.set_worktrees(paths(&["a"]));
        let now = Instant::now();
        schedule.take_due(now, READERS);
        schedule.done("/w/a", now);
        schedule.set_worktrees(paths(&["a", "b", "a"]));

        assert_eq!(schedule.take_due(now, READERS), paths(&["b"]));
    }

    #[test]
    fn wait_gives_the_next_read_time_and_skips_reads_in_flight() {
        let mut schedule = Schedule::default();
        let now = Instant::now();

        assert_eq!(schedule.wait(now), None);

        schedule.set_worktrees(paths(&["a"]));

        assert_eq!(schedule.wait(now), Some(Duration::ZERO));

        schedule.take_due(now, READERS);

        assert_eq!(schedule.wait(now), None);

        schedule.done("/w/a", now);

        assert_eq!(schedule.wait(now), Some(STATS_EVERY));
        assert_eq!(schedule.wait(now + STATS_EVERY), Some(Duration::ZERO));
    }

    struct StubApi {
        active: AtomicUsize,
        maximum: AtomicUsize,
        calls: Sender<String>,
        failures: Mutex<HashSet<String>>,
    }

    impl StubApi {
        fn new() -> (Arc<Self>, Receiver<String>) {
            let (calls, receiver) = mpsc::channel();

            (
                Arc::new(Self {
                    active: AtomicUsize::new(0),
                    maximum: AtomicUsize::new(0),
                    calls,
                    failures: Mutex::new(HashSet::new()),
                }),
                receiver,
            )
        }
    }

    impl Api for StubApi {
        fn worktree_stats(&self, worktree: &str) -> Result<WorktreeStats, String> {
            let active = self.active.fetch_add(1, Ordering::SeqCst) + 1;
            self.maximum.fetch_max(active, Ordering::SeqCst);
            self.calls.send(worktree.to_string()).unwrap();
            thread::sleep(Duration::from_millis(50));
            self.active.fetch_sub(1, Ordering::SeqCst);

            if self.failures.lock().unwrap().contains(worktree) {
                return Err("stats failed".to_string());
            }

            Ok(WorktreeStats {
                path: worktree.to_string(),
                ..WorktreeStats::default()
            })
        }

        fn repos(&self) -> Result<ReposReply, String> {
            unreachable!()
        }

        fn prs(&self, _: &str, _: bool) -> Result<PrsReply, String> {
            unreachable!()
        }

        fn issues(&self, _: &str) -> Result<Vec<Issue>, String> {
            unreachable!()
        }

        fn marks(&self) -> Result<Marks, String> {
            unreachable!()
        }

        fn github(&self, _: &str, _: bool) -> Result<Option<RepoGithub>, String> {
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

    fn next_stats(updates: &Receiver<Update>) -> WorktreeStats {
        match updates.recv_timeout(WAIT).unwrap() {
            Update::Stats(stats) => stats,
            update => panic!("expected stats, got {update:?}"),
        }
    }

    #[test]
    fn the_thread_sends_one_update_per_worktree_and_never_runs_more_than_four_reads() {
        let (api, calls) = StubApi::new();
        let (sender, updates) = mpsc::channel();
        let requests = spawn(api.clone(), sender);
        let worktrees = paths(&["a", "b", "c", "d", "e", "f"]);
        requests
            .send(StatsRequest::Worktrees(worktrees.clone()))
            .unwrap();
        let mut received = HashSet::new();

        for _ in &worktrees {
            received.insert(next_stats(&updates).path);
        }

        assert_eq!(received, worktrees.iter().cloned().collect());
        assert_eq!(calls.try_iter().count(), worktrees.len());
        assert!(api.maximum.load(Ordering::SeqCst) <= READERS);
        assert!(updates.try_recv().is_err());
    }

    #[test]
    fn the_thread_refreshes_every_worktree_and_keeps_failed_reads_silent() {
        let (api, calls) = StubApi::new();
        api.failures.lock().unwrap().insert("/w/b".to_string());
        let (sender, updates) = mpsc::channel();
        let requests = spawn(api.clone(), sender);
        requests
            .send(StatsRequest::Worktrees(paths(&["a", "b"])))
            .unwrap();

        assert_eq!(next_stats(&updates).path, "/w/a");
        assert!(calls.recv_timeout(WAIT).is_ok());
        assert!(calls.recv_timeout(WAIT).is_ok());
        assert!(updates.recv_timeout(Duration::from_millis(100)).is_err());

        api.failures.lock().unwrap().clear();
        requests.send(StatsRequest::ReadAll).unwrap();

        let received = HashSet::from([next_stats(&updates).path, next_stats(&updates).path]);

        assert_eq!(received, paths(&["a", "b"]).into_iter().collect());
        assert!(updates.try_recv().is_err());
    }

    #[test]
    fn the_thread_stops_reading_worktrees_missing_from_repos() {
        let (api, calls) = StubApi::new();
        let (sender, updates) = mpsc::channel();
        let requests = spawn(api, sender);
        requests
            .send(StatsRequest::Worktrees(paths(&["a", "b"])))
            .unwrap();
        next_stats(&updates);
        next_stats(&updates);
        calls.recv_timeout(WAIT).unwrap();
        calls.recv_timeout(WAIT).unwrap();
        requests
            .send(StatsRequest::Worktrees(paths(&["a"])))
            .unwrap();
        requests.send(StatsRequest::ReadAll).unwrap();

        assert_eq!(next_stats(&updates).path, "/w/a");
        assert_eq!(calls.recv_timeout(WAIT).unwrap(), "/w/a");
        assert!(updates.recv_timeout(Duration::from_millis(100)).is_err());
        assert!(calls.try_recv().is_err());
    }
}
