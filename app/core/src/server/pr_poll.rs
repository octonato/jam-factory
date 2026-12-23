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

//! Lists the open pull requests of the configured main checkouts in the background, one due repo at a time.

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::prs::{self, Runner, SystemRunner, check_prs};
use super::repos::{RepoList, find_main, polled_paths};

/// The time between two wakes of the poller thread.
pub const WAKE_EVERY: Duration = Duration::from_secs(5);

/// The least time between the end of one background poll and the start of the next.
pub const MIN_GAP: Duration = Duration::from_secs(10);

/// The due time and the last poll or listing of one main checkout.
struct Slot {
    due: Option<Instant>,
    polled: Option<Instant>,
}

/// The due time of each main checkout and the end of the last background poll.
#[derive(Default)]
pub struct Schedule {
    slots: BTreeMap<PathBuf, Slot>,
    last_end: Option<Instant>,
}

impl Schedule {
    /// The due main checkout to poll at `now`, the one due first, or `None`.
    /// It follows the poll `intervals`, the listing times of `listed_at` and the draws of `random` in `[0, 1)`.
    pub fn next(
        &mut self,
        now: Instant,
        intervals: &BTreeMap<PathBuf, Option<Duration>>,
        listed_at: &dyn Fn(&str) -> Option<Instant>,
        random: &mut dyn FnMut() -> f64,
    ) -> Option<PathBuf> {
        self.slots
            .retain(|main, _| matches!(intervals.get(main), Some(Some(_))));

        for (main, interval) in intervals {
            let Some(interval) = *interval else {
                continue;
            };

            let slot = self.slots.entry(main.clone()).or_insert_with(|| Slot {
                due: after(now, interval, random()),
                polled: None,
            });

            if let Some(listed) = listed_at(&main.display().to_string())
                && slot.polled.is_none_or(|polled| listed > polled)
            {
                slot.due = after(listed, interval, jitter(random()));
                slot.polled = Some(listed);
            }
        }

        if self
            .last_end
            .is_some_and(|end| now.saturating_duration_since(end) < MIN_GAP)
        {
            return None;
        }

        self.slots
            .iter()
            .filter_map(|(main, slot)| Some((main, slot.due?)))
            .filter(|(_, due)| *due <= now)
            .min_by_key(|(_, due)| *due)
            .map(|(main, _)| main.clone())
    }

    /// Records a poll of `main` that ended at `end`, and makes it due again after its `interval` with the jitter of a `random` draw.
    pub fn polled(
        &mut self,
        main: &Path,
        end: Instant,
        interval: Duration,
        random: &mut dyn FnMut() -> f64,
    ) {
        let slot = Slot {
            due: after(end, interval, jitter(random())),
            polled: Some(end),
        };

        self.slots.insert(main.to_path_buf(), slot);
        self.last_end = Some(end);
    }
}

/// The jitter factor of the random draw `value`, between 0.8 and 1.2.
fn jitter(value: f64) -> f64 {
    0.8 + 0.4 * value
}

/// The time `interval` times `factor` after `start`, or `None` when it overflows.
fn after(start: Instant, interval: Duration, factor: f64) -> Option<Instant> {
    let delay = Duration::try_from_secs_f64(interval.as_secs_f64() * factor).ok()?;

    start.checked_add(delay)
}

/// A random draw in `[0, 1)`.
fn random() -> f64 {
    static STATE: LazyLock<RandomState> = LazyLock::new(RandomState::new);
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let bits = STATE.hash_one(count) >> 11;

    bits as f64 / (1u64 << 53) as f64
}

/// Starts the thread that lists the pull requests of the due main checkouts of `repos` until `stop` is set.
pub fn start(repos: Arc<dyn RepoList>, stop: Arc<AtomicBool>) -> io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("jam-board-prs".to_string())
        .spawn(move || run(repos.as_ref(), &stop))
}

/// Wakes every `WAKE_EVERY` until `stop` is set.
fn run(repos: &dyn RepoList, stop: &AtomicBool) {
    let runner = SystemRunner { bin: None };
    let mut schedule = Schedule::default();

    while !stop.load(Ordering::SeqCst) {
        wake(repos, &mut schedule, &runner);

        thread::sleep(WAKE_EVERY);
    }
}

/// Lists the pull requests of the main checkout of `repos` that `schedule` gives, if any, with `runner`.
fn wake(repos: &dyn RepoList, schedule: &mut Schedule, runner: &dyn Runner) {
    let Ok(intervals) = polled_intervals(repos) else {
        return;
    };

    let listed_at = |main: &str| prs::CACHE.listed_at(main);

    let Some(main) = schedule.next(Instant::now(), &intervals, &listed_at, &mut random) else {
        return;
    };

    let Some(&Some(interval)) = intervals.get(&main) else {
        return;
    };

    if let Some(repo) = find_main(repos, &main) {
        let user = repos.github_user().ok().flatten();

        let _ = check_prs(&repo, user.as_deref(), runner, &prs::CACHE);
    }

    schedule.polled(&main, Instant::now(), interval, &mut random);
}

/// The poll interval of each main checkout in the `polled_paths` of `repos`.
fn polled_intervals(repos: &dyn RepoList) -> Result<BTreeMap<PathBuf, Option<Duration>>, String> {
    let polled = polled_paths(repos)?;
    let mut intervals = repos.poll_intervals()?;

    intervals.retain(|main, _| polled.contains(main));

    Ok(intervals)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    const TEN_MINUTES: Duration = Duration::from_secs(10 * 60);

    fn minutes(count: u64) -> Duration {
        Duration::from_secs(count * 60)
    }

    fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    /// The poll intervals of `repos`, by main checkout path.
    fn intervals(repos: &[(&str, Option<Duration>)]) -> BTreeMap<PathBuf, Option<Duration>> {
        repos
            .iter()
            .map(|(path, interval)| (PathBuf::from(path), *interval))
            .collect()
    }

    /// A random source that always gives `value`.
    fn fixed(value: f64) -> impl FnMut() -> f64 {
        move || value
    }

    /// A random source that gives `values` in order.
    fn scripted(values: &[f64]) -> impl FnMut() -> f64 {
        let mut values = values.iter().copied();

        move || values.next().expect("a scripted random value")
    }

    /// No listing of any main checkout.
    fn never(_: &str) -> Option<Instant> {
        None
    }

    #[test]
    fn a_new_repo_is_due_within_its_first_interval() {
        let now = Instant::now();
        let repos = intervals(&[("/a", Some(TEN_MINUTES))]);
        let mut schedule = Schedule::default();
        let mut random = fixed(0.5);

        assert_eq!(schedule.next(now, &repos, &never, &mut random), None);
        assert_eq!(
            schedule.next(now + minutes(4), &repos, &never, &mut random),
            None
        );
        assert_eq!(
            schedule.next(now + minutes(5), &repos, &never, &mut random),
            Some(PathBuf::from("/a"))
        );
    }

    #[test]
    fn the_next_due_time_has_jitter_between_0_8_and_1_2() {
        let end = Instant::now();
        let main = Path::new("/a");
        let repos = intervals(&[("/a", Some(TEN_MINUTES))]);

        let mut schedule = Schedule::default();
        schedule.polled(main, end, TEN_MINUTES, &mut fixed(0.0));

        let at = |schedule: &mut Schedule, after: Duration| {
            schedule.next(end + after, &repos, &never, &mut fixed(0.5))
        };

        assert_eq!(at(&mut schedule, minutes(8) - seconds(1)), None);
        assert_eq!(at(&mut schedule, minutes(8)), Some(main.to_path_buf()));

        let mut schedule = Schedule::default();
        schedule.polled(main, end, TEN_MINUTES, &mut fixed(0.999));

        assert_eq!(at(&mut schedule, minutes(11) + seconds(59)), None);
        assert_eq!(at(&mut schedule, minutes(12)), Some(main.to_path_buf()));
    }

    #[test]
    fn only_one_repo_per_wake_and_never_within_the_gap() {
        let now = Instant::now();
        let repos = intervals(&[("/a", Some(TEN_MINUTES)), ("/b", Some(TEN_MINUTES))]);
        let mut schedule = Schedule::default();

        assert_eq!(
            schedule.next(now, &repos, &never, &mut scripted(&[0.4, 0.2])),
            None
        );

        let mut random = fixed(0.5);

        assert_eq!(
            schedule.next(now + minutes(5), &repos, &never, &mut random),
            Some(PathBuf::from("/b"))
        );

        let end = now + minutes(5) + seconds(30);
        schedule.polled(Path::new("/b"), end, TEN_MINUTES, &mut random);

        assert_eq!(
            schedule.next(end + seconds(9), &repos, &never, &mut random),
            None
        );
        assert_eq!(
            schedule.next(end + seconds(10), &repos, &never, &mut random),
            Some(PathBuf::from("/a"))
        );
    }

    #[test]
    fn ten_repos_keep_their_interval() {
        let start = Instant::now();
        let poll_time = seconds(3);
        let interval = minutes(5);

        let paths: Vec<String> = (0..10).map(|index| format!("/repo-{index}")).collect();
        let repos: BTreeMap<PathBuf, Option<Duration>> = paths
            .iter()
            .map(|path| (PathBuf::from(path), Some(interval)))
            .collect();

        let values = [0.1, 0.9, 0.3, 0.7, 0.5, 0.2, 0.8, 0.4, 0.6, 0.0];
        let mut draws = values.iter().copied().cycle();
        let mut random = move || draws.next().expect("a scripted random value");

        let mut schedule = Schedule::default();
        let mut polls: BTreeMap<PathBuf, usize> = BTreeMap::new();
        let mut starts: Vec<Instant> = Vec::new();
        let mut now = start;

        while now < start + minutes(60) {
            if let Some(main) = schedule.next(now, &repos, &never, &mut random) {
                let end = now + poll_time;

                schedule.polled(&main, end, interval, &mut random);
                *polls.entry(main).or_default() += 1;
                starts.push(now);

                now = end;
            }

            now += WAKE_EVERY;
        }

        for path in &paths {
            let count = polls.get(Path::new(path)).copied().unwrap_or(0);

            assert!(count >= 10, "{path} polled {count} times");
        }

        for pair in starts.windows(2) {
            assert!(pair[1] - pair[0] >= MIN_GAP, "{pair:?}");
        }
    }

    #[test]
    fn a_repo_turned_off_or_removed_is_never_polled() {
        let now = Instant::now();
        let both = intervals(&[("/a", Some(TEN_MINUTES)), ("/b", Some(TEN_MINUTES))]);
        let turned_off = intervals(&[("/a", Some(TEN_MINUTES)), ("/b", None)]);
        let removed = intervals(&[("/a", Some(TEN_MINUTES))]);

        for later in [turned_off, removed] {
            let mut schedule = Schedule::default();
            let mut random = fixed(0.0);

            assert_eq!(
                schedule.next(now, &both, &never, &mut scripted(&[0.5, 0.1])),
                None
            );
            assert_eq!(
                schedule.next(now + TEN_MINUTES, &later, &never, &mut random),
                Some(PathBuf::from("/a"))
            );

            let end = now + TEN_MINUTES;
            schedule.polled(Path::new("/a"), end, TEN_MINUTES, &mut random);

            assert_eq!(
                schedule.next(end + minutes(7), &later, &never, &mut random),
                None
            );
            assert_eq!(
                schedule.next(end + minutes(8), &later, &never, &mut random),
                Some(PathBuf::from("/a"))
            );
        }
    }

    #[test]
    fn a_hidden_repo_has_no_poll_interval() {
        /// The main checkouts `/a` and `/b`, with `/b` hidden.
        struct HiddenRepos;

        impl RepoList for HiddenRepos {
            fn paths(&self) -> Result<Vec<PathBuf>, String> {
                Ok(vec![PathBuf::from("/a"), PathBuf::from("/b")])
            }

            fn hidden(&self) -> Result<BTreeSet<PathBuf>, String> {
                Ok(BTreeSet::from([PathBuf::from("/b")]))
            }
        }

        assert_eq!(
            polled_intervals(&HiddenRepos),
            Ok(intervals(&[("/a", Some(minutes(5)))]))
        );
    }

    #[test]
    fn a_tui_listing_moves_the_due_time() {
        let now = Instant::now();
        let main = Path::new("/a");
        let repos = intervals(&[("/a", Some(TEN_MINUTES))]);
        let listed = |_: &str| Some(now + minutes(4));

        let mut schedule = Schedule::default();
        schedule.polled(main, now, TEN_MINUTES, &mut fixed(0.5));

        assert_eq!(
            schedule.next(now + minutes(10), &repos, &listed, &mut fixed(0.5)),
            None
        );
        assert_eq!(
            schedule.next(now + minutes(13), &repos, &listed, &mut fixed(0.0)),
            None,
            "a listing moves the due time once"
        );
        assert_eq!(
            schedule.next(now + minutes(14), &repos, &listed, &mut fixed(0.5)),
            Some(main.to_path_buf())
        );

        let listed = |_: &str| Some(now);
        let mut schedule = Schedule::default();

        assert_eq!(
            schedule.next(now, &repos, &listed, &mut fixed(0.0)),
            None,
            "a listing before the first poll counts as a poll"
        );
        assert_eq!(
            schedule.next(now + minutes(8), &repos, &listed, &mut fixed(0.0)),
            Some(main.to_path_buf())
        );
    }

    #[test]
    fn random_stays_in_0_to_1() {
        let draws: Vec<f64> = (0..1000).map(|_| random()).collect();

        for draw in &draws {
            assert!((0.0..1.0).contains(draw), "{draw}");
        }

        assert!(draws.iter().any(|draw| *draw != draws[0]), "{draws:?}");
    }
}
