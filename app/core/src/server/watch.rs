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

//! Watches linked review PRs for new commits and comments, retaining submitted reviews.
//! Watches the user's own PRs for comments and reviews by other people.
//! Routes: `GET /api/notifications`, `GET /api/watch?path=<worktree>&number=<N>` and
//! `POST /api/notifications/dismiss?path=<worktree>&number=<N>`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use jam_factory_store::git::GitMode;
use jam_factory_store::{SessionEntry, SessionRef};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::api::{json_response, query_field, same_origin, segments};
use super::http::{Request, Response};
use super::prs::{self, Pr, PrCache, Runner, SystemRunner, list_prs, pr_number};
use super::repo_github;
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
    /// Whether the PR is authored by the GitHub user.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub submitted: Option<Submission>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acknowledged_head: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comments: Option<Comments>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acknowledged_comments: Option<Comments>,
}

/// The latest review actually posted through the board, including its reviewed commit when known.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Submission {
    pub review: u64,
    pub posted: String,
    pub head: Option<String>,
    /// Comment IDs at `posted` already present before this review was submitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment_ids: Option<Vec<String>>,
}

/// A comment creation watermark. IDs distinguish comments created within the same second.
/// Missing IDs in legacy records are resolved by the next complete poll.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Comments {
    pub at: String,
    pub ids: Option<Vec<String>>,
}

/// A live watched PR with a submitted review, whether or not new activity is outstanding.
#[derive(Debug, PartialEq, Serialize)]
pub struct Reviewed {
    pub repo: String,
    pub number: u64,
    pub worktree: String,
}

/// A watched PR whose head moved past its worktree's HEAD.
#[derive(Debug, PartialEq, Serialize)]
pub struct Notification {
    pub repo: String,
    pub number: u64,
    pub worktree: String,
    pub head: String,
}

/// An own watched PR with comments or reviews by other people since its last dismissal.
#[derive(Debug, PartialEq, Serialize)]
pub struct OwnNotification {
    pub repo: String,
    pub number: u64,
    pub worktree: String,
}

/// A live watched PR whose latest review round has a comment to post.
#[derive(Debug, PartialEq, Serialize)]
pub struct ToSubmit {
    pub repo: String,
    pub number: u64,
    pub worktree: String,
}

/// The content of the watches file.
#[derive(Serialize, Deserialize)]
struct File {
    watches: Vec<Watch>,
}

/// The watches, the last known HEAD and branch of each worktree by its path, the (worktree, head) pairs whose worktree holds the head,
/// and the (worktree, PR number) pairs of the ready reviews.
#[derive(Default)]
struct State {
    watches: Vec<Watch>,
    heads: HashMap<String, String>,
    branches: HashMap<String, String>,
    held: HashSet<(String, String)>,
    ready: HashSet<(String, u64)>,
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
                ready: HashSet::new(),
            }),
        }
    }

    /// The watches, in order.
    pub fn list(&self) -> Vec<Watch> {
        self.state().watches.clone()
    }

    /// Outstanding activity of watches on their associated worktree branch.
    pub fn notifications(&self) -> Vec<Notification> {
        let state = self.state();

        state
            .watches
            .iter()
            .filter(|watch| !watch.ended && !watch.own)
            .filter_map(|watch| {
                let head = watch.head.as_ref()?;
                if !on_branch(&state, watch) {
                    return None;
                }

                let commits = if let Some(acknowledged) = watch
                    .acknowledged_head
                    .as_ref()
                    .filter(|_| watch.submitted.is_some())
                {
                    acknowledged != head
                } else {
                    let local = state.heads.get(&watch.worktree)?;
                    let held = state.held.contains(&(watch.worktree.clone(), head.clone()));
                    head != local && !held && watch.dismissed.as_ref() != Some(head)
                };
                let comments = watch
                    .acknowledged_comments
                    .as_ref()
                    .is_some_and(|acknowledged| {
                        watch
                            .comments
                            .as_ref()
                            .is_some_and(|comments| comments_after(comments, acknowledged))
                    });

                (commits || comments).then(|| Notification {
                    repo: watch.repo.clone(),
                    number: watch.number,
                    worktree: watch.worktree.clone(),
                    head: head.clone(),
                })
            })
            .collect()
    }

    /// Successfully reviewed live PRs on their associated worktree branch.
    pub fn reviewed(&self) -> Vec<Reviewed> {
        let state = self.state();
        state
            .watches
            .iter()
            .filter(|watch| {
                !watch.ended && !watch.own && watch.submitted.is_some() && on_branch(&state, watch)
            })
            .map(|watch| Reviewed {
                repo: watch.repo.clone(),
                number: watch.number,
                worktree: watch.worktree.clone(),
            })
            .collect()
    }

    /// Live own watches whose worktree is on the PR branch and that have comments after the last dismissal.
    pub fn own_notifications(&self) -> Vec<OwnNotification> {
        let state = self.state();

        state
            .watches
            .iter()
            .filter(|watch| watch.own && !watch.ended && on_branch(&state, watch))
            .filter(
                |watch| match (&watch.comments, &watch.acknowledged_comments) {
                    (Some(comments), Some(acknowledged)) => comments_after(comments, acknowledged),
                    _ => false,
                },
            )
            .map(|watch| OwnNotification {
                repo: watch.repo.clone(),
                number: watch.number,
                worktree: watch.worktree.clone(),
            })
            .collect()
    }

    /// Live watches, own ones too, whose worktree is on the PR branch and whose review is ready to submit.
    pub fn to_submit(&self) -> Vec<ToSubmit> {
        let state = self.state();

        state
            .watches
            .iter()
            .filter(|watch| !watch.ended && on_branch(&state, watch))
            .filter(|watch| {
                state
                    .ready
                    .contains(&(watch.worktree.clone(), watch.number))
            })
            .map(|watch| ToSubmit {
                repo: watch.repo.clone(),
                number: watch.number,
                worktree: watch.worktree.clone(),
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
                watch.acknowledged_head = watch.head.clone();
                // Keep a submission cutoff even when the last observed comment predates it.
                let comments = watch
                    .acknowledged_comments
                    .clone()
                    .into_iter()
                    .chain(watch.comments.clone())
                    .max_by(|a, b| a.at.cmp(&b.at));
                watch.acknowledged_comments = comments.or_else(|| {
                    Some(Comments {
                        at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Nanos, true),
                        ids: None,
                    })
                });
                found = true;
            }
        });

        found
    }

    /// Reconciles a just-posted review immediately, including when its prior GitHub head was stale.
    pub(super) fn just_submitted(&self, worktree: &str, number: u64, previous_head: Option<&str>) {
        self.update(|watches| {
            if let Some(watch) = watches
                .iter_mut()
                .find(|watch| !watch.ended && watch.worktree == worktree && watch.number == number)
            {
                let head = watch
                    .submitted
                    .as_ref()
                    .and_then(|submission| submission.head.clone());
                // This review was just posted, rather than recovered from history.
                watch.acknowledged_head = head.clone();
                if watch.head.as_deref() == previous_head
                    && let Some(head) = head
                {
                    watch.head = Some(head);
                }
            }
        });
    }

    /// Keeps `head` as the HEAD of `worktree`.
    pub fn set_local_head(&self, worktree: &str, head: &str) {
        self.state()
            .heads
            .insert(worktree.to_string(), head.to_string());
    }

    /// Watches the PR of each live review session, finds the ready reviews, drops the watches of removed worktrees,
    /// reads each worktree's HEAD and branch, and checks whether it holds its watch's head.
    /// It returns true when it added a watch.
    pub fn scan(&self, store: &dyn Store, repos: &dyn RepoList, runner: &dyn Runner) -> bool {
        let mut added = false;

        if let Ok(sessions) = store.list_sessions() {
            added = self.register(store, repos, &sessions);

            let ready = sessions
                .iter()
                .filter_map(|entry| ready_review(store, entry))
                .collect();
            self.state().ready = ready;
        }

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

    /// Watches the user's own linked PRs. Stores the GitHub head of each open PR with a watch.
    /// Ends the watches of merged or closed PRs, and revives those of reopened PRs.
    pub fn poll_github(&self, repos: &dyn RepoList, runner: &dyn Runner, cache: &PrCache) {
        let watches = self.list();

        let Ok(paths) = repos::polled_paths(repos) else {
            return;
        };

        let user = repos.github_user().ok().flatten();

        let polled: Vec<PathBuf> = if user.is_some() {
            paths
        } else {
            paths
                .into_iter()
                .filter(|path| {
                    watches
                        .iter()
                        .any(|watch| (!watch.ended || !watch.own) && Path::new(&watch.repo) == path)
                })
                .collect()
        };

        for main in repos::list(&polled) {
            self.poll_main(&main, user.as_deref(), runner, cache);
        }
    }

    /// Registers the live reviews and finalized submissions of `sessions`, returning whether new watches or submissions need a poll.
    fn register(&self, store: &dyn Store, repos: &dyn RepoList, sessions: &[SessionEntry]) -> bool {
        let submitted: Vec<_> = sessions
            .iter()
            .filter_map(|entry| {
                let (number, worktree) = review_pr(entry)?;
                let submission = latest_submission(store, entry, number);
                let finalized = entry
                    .data
                    .as_ref()?
                    .get("finalized")
                    .and_then(Value::as_bool)
                    == Some(true);
                (!finalized || submission.is_some()).then_some((
                    number,
                    worktree,
                    entry.branch.as_str(),
                    submission,
                ))
            })
            .collect();
        let watched = self.list();

        let found: Vec<Watch> = submitted
            .iter()
            .map(|(number, worktree, branch, _)| (*number, *worktree, *branch))
            .filter(|(number, worktree, _)| {
                !watched
                    .iter()
                    .any(|watch| watch.number == *number && watch.worktree == *worktree)
            })
            .filter(|(_, worktree, _)| Path::new(worktree).is_dir())
            .filter_map(|(number, worktree, branch)| {
                let (main, linked) = linked_worktree(repos, Path::new(worktree))?;
                if linked
                    .branch
                    .as_deref()
                    .and_then(|branch| branch.rsplit('/').next())
                    != Some(branch)
                {
                    return None;
                }

                Some(Watch {
                    repo: main.path,
                    number,
                    worktree: linked.path,
                    branch: linked.branch,
                    head: None,
                    dismissed: None,
                    ended: false,
                    own: false,
                    submitted: None,
                    acknowledged_head: None,
                    comments: None,
                    acknowledged_comments: None,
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

        let before = self.list();
        self.update(|watches| {
            for (number, worktree, branch, submission) in &submitted {
                let Some(submission) = submission else {
                    continue;
                };
                if let Some(watch) = watches.iter_mut().find(|watch| {
                    watch.number == *number
                        && watch.worktree == *worktree
                        && !watch.ended
                        && watch
                            .branch
                            .as_deref()
                            .is_none_or(|known| known.rsplit('/').next() == Some(*branch))
                }) {
                    apply_submission(watch, submission);
                }
            }
        });

        added || self.list() != before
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

    /// Registers an own watch for each linked worktree of `main` whose branch matches an open PR by `user` in `prs`.
    fn register_own(&self, main: &Repo, prs: &[Pr], user: &str) {
        let found: Vec<Watch> = main
            .worktrees
            .iter()
            .filter_map(|worktree| {
                let branch = worktree.branch.as_ref()?;
                let pr = prs
                    .iter()
                    .find(|pr| &pr.branch == branch && pr.author == user)?;

                Some(Watch {
                    repo: main.path.clone(),
                    number: pr.number,
                    worktree: worktree.path.clone(),
                    branch: Some(branch.clone()),
                    head: None,
                    dismissed: None,
                    ended: false,
                    own: true,
                    submitted: None,
                    acknowledged_head: None,
                    comments: None,
                    acknowledged_comments: None,
                })
            })
            .collect();

        self.update(|watches| {
            for watch in found {
                let exists = watches
                    .iter()
                    .any(|other| other.repo == watch.repo && other.number == watch.number);

                if !exists {
                    watches.push(watch);
                }
            }
        });
    }

    /// Watches the own PRs of `user` in `main`. Stores the GitHub head of each open PR with a watch.
    /// Ends the watches of merged or closed PRs, and revives those of reopened PRs.
    fn poll_main(&self, main: &Repo, user: Option<&str>, runner: &dyn Runner, cache: &PrCache) {
        let Ok(prs) = list_prs(main, user, runner, cache) else {
            return;
        };

        if let Some(user) = user {
            self.register_own(main, &prs, user);
        }

        let mut heads = HashMap::new();
        let mut ended = Vec::new();
        let mut activities = HashMap::new();

        let watches = self.list();

        for watch in watches.iter().filter(|watch| watch.repo == main.path) {
            match prs.iter().find(|pr| pr.number == watch.number) {
                Some(pr) if !pr.head.is_empty() => {
                    heads.insert(watch.number, pr.head.clone());

                    let fetch = if watch.own {
                        user.is_some()
                    } else {
                        watch.submitted.is_some() || watch.dismissed.is_some()
                    };
                    let exclude = if watch.own { user } else { None };

                    if fetch
                        && let Ok(activity) =
                            comments(Path::new(&main.path), watch.number, runner, exclude)
                    {
                        activities.insert(watch.number, activity);
                    }
                }
                Some(_) => {}
                None if !watch.ended && is_closed(main, watch.number, runner) => {
                    ended.push(watch.number)
                }
                None => {}
            }
        }

        self.update(|current| {
            for watch in current.iter_mut().filter(|watch| watch.repo == main.path) {
                // A review submitted during this poll establishes a newer observation.
                let previous = watches.iter().find(|previous| {
                    previous.number == watch.number && previous.worktree == watch.worktree
                });
                if previous.is_none_or(|previous| previous.submitted != watch.submitted) {
                    continue;
                }
                if ended.contains(&watch.number) {
                    watch.ended = true;
                } else if prs.iter().any(|pr| pr.number == watch.number) {
                    watch.ended = false;
                }

                if let Some(head) = heads.get(&watch.number) {
                    watch.head = Some(head.clone());
                }
                if let Some(activity) = activities.get(&watch.number) {
                    // New own watches and legacy dismissed watches have no comment baseline. Establish one once.
                    if (watch.own || (watch.submitted.is_none() && watch.dismissed.is_some()))
                        && watch.acknowledged_comments.is_none()
                    {
                        watch.acknowledged_comments = activity.latest().or_else(|| {
                            Some(Comments {
                                at: chrono::Utc::now()
                                    .to_rfc3339_opts(chrono::SecondsFormat::Nanos, true),
                                ids: Some(Vec::new()),
                            })
                        });
                    }
                    if let Some(submission) = watch
                        .submitted
                        .as_mut()
                        .filter(|submission| submission.head.is_none())
                        && let Some(head) = activity.review_heads.get(&submission.review)
                    {
                        submission.head = Some(head.clone());
                        // Recover the reviewed commit without replacing a later dismissal.
                        if watch.acknowledged_head.is_none() {
                            watch.acknowledged_head = Some(head.clone());
                        }
                    }
                    if let Some(acknowledged) = watch
                        .acknowledged_comments
                        .as_mut()
                        .filter(|ack| ack.ids.is_none())
                    {
                        let ids = if let Some(submission) = watch
                            .submitted
                            .as_ref()
                            .filter(|submission| submission.posted == acknowledged.at)
                        {
                            // Legacy submissions have no snapshot. Only the posted review
                            // is known to belong to their submission-time baseline.
                            let mut ids = submission.comment_ids.clone().unwrap_or_default();
                            ids.push(format!("review:{}", submission.review));
                            ids
                        } else {
                            activity.at(&acknowledged.at)
                        };
                        acknowledged.ids = Some(ids);
                    }
                    if let Some(latest) = activity.latest()
                        && watch
                            .comments
                            .as_ref()
                            .is_none_or(|known| latest.at >= known.at)
                    {
                        watch.comments = Some(latest);
                    }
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

/// Answers `GET /api/notifications` with the notifications and the reviews to submit of `watches`, and the new pull requests of `prs::CACHE`.
pub fn get(watches: &Watches) -> Response {
    get_with(watches, &prs::CACHE)
}

/// Answers `GET /api/notifications` with the notifications and the reviews to submit of `watches`, and the new pull requests of `cache`.
pub fn get_with(watches: &Watches, cache: &PrCache) -> Response {
    json_response(&json!({
        "notifications": watches.notifications(),
        "reviewed": watches.reviewed(),
        "own": watches.own_notifications(),
        "toSubmit": watches.to_submit(),
        "newPrs": cache.new_prs(),
    }))
}

/// Answers `GET /api/watch` with the head and the end state of the watch of the PR in `number` in the worktree in `path`.
pub fn get_watch(watches: &Watches, target: &str) -> Response {
    let Some(path) = query_field(target, "path") else {
        return Response::error(404);
    };

    let Some(number) = pr_number(target) else {
        return Response::error(404);
    };

    let watch = watches
        .list()
        .into_iter()
        .filter(|watch| watch.worktree == path && watch.number == number)
        .min_by_key(|watch| watch.ended);

    let Some(watch) = watch else {
        return Response::error(404);
    };

    json_response(&json!({ "head": watch.head, "ended": watch.ended }))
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
    repo_github::poll(
        repos,
        &runner,
        &prs::CACHE,
        &repo_github::CACHE,
        &repo_github::utc_now,
    );
    let mut polled = Instant::now();

    while !stop.load(Ordering::SeqCst) {
        let added = watches.scan(store, repos, &runner);

        if added || polled.elapsed() >= POLL_EVERY {
            watches.poll_github(repos, &runner, &prs::CACHE);
            repo_github::poll(
                repos,
                &runner,
                &prs::CACHE,
                &repo_github::CACHE,
                &repo_github::utc_now,
            );
            polled = Instant::now();
        }

        thread::sleep(SCAN_EVERY);
    }
}

/// Whether the worktree is still on the branch that established the watch.
fn on_branch(state: &State, watch: &Watch) -> bool {
    watch
        .branch
        .as_ref()
        .is_none_or(|branch| state.branches.get(&watch.worktree) == Some(branch))
}

fn comments_after(comments: &Comments, acknowledged: &Comments) -> bool {
    comments.at > acknowledged.at
        || (comments.at == acknowledged.at
            && acknowledged.ids.as_ref().is_some_and(|ids| {
                comments
                    .ids
                    .as_ref()
                    .is_some_and(|latest| latest.iter().any(|id| !ids.contains(id)))
            }))
}

/// Canonical UTC timestamps compare chronologically, including fractional seconds and offsets.
pub(super) fn timestamp(text: &str) -> Option<String> {
    chrono::DateTime::parse_from_rfc3339(text).ok().map(|time| {
        time.with_timezone(&chrono::Utc)
            .to_rfc3339_opts(chrono::SecondsFormat::Nanos, true)
    })
}

fn record_field<'a>(record: &'a str, name: &str) -> Option<&'a str> {
    // Body text is arbitrary Markdown, so only inspect the record's metadata.
    record.split("\n## Body").next()?.lines().find_map(|line| {
        line.strip_prefix("- ")?
            .strip_prefix(name)?
            .strip_prefix(": ")
            .map(str::trim)
    })
}

/// The latest actual posted round across all rounds of a session, regardless of its current stage.
fn latest_submission(store: &dyn Store, entry: &SessionEntry, number: u64) -> Option<Submission> {
    let session = SessionRef::new(&entry.org, &entry.repo, &entry.branch, &entry.session).ok()?;
    store
        .list_files(&session)
        .ok()?
        .iter()
        .filter(|path| {
            path.strip_prefix("round-")
                .and_then(|path| path.split_once('/'))
                .is_some_and(|(round, name)| {
                    name == "submitted.md" && round.parse::<u64>().is_ok_and(|round| round > 0)
                })
        })
        .filter_map(|path| {
            let record = store.read_file(&session, path).ok()?.content;
            if record_field(&record, "pr")?.parse::<u64>().ok()? != number {
                return None;
            }
            Some(Submission {
                review: record_field(&record, "review")?
                    .parse::<u64>()
                    .ok()
                    .filter(|id| *id > 0)?,
                posted: timestamp(record_field(&record, "posted")?)?,
                head: record_field(&record, "head")
                    .filter(|head| !head.is_empty())
                    .map(str::to_string),
                comment_ids: record_field(&record, "comment-ids")
                    .and_then(|ids| serde_json::from_str(ids).ok()),
            })
        })
        .max_by(|a, b| (&a.posted, a.review).cmp(&(&b.posted, b.review)))
}

fn apply_submission(watch: &mut Watch, submission: &Submission) {
    if watch.submitted.as_ref().is_some_and(|known| {
        (&known.posted, known.review) >= (&submission.posted, submission.review)
    }) {
        return;
    }

    let mut ids = submission.comment_ids.clone().unwrap_or_default();
    ids.push(format!("review:{}", submission.review));
    ids.sort();
    ids.dedup();
    // The first historical submission can predate an already dismissed commit.
    watch.acknowledged_head = if watch.submitted.is_none() {
        watch.dismissed.clone().or_else(|| submission.head.clone())
    } else {
        submission.head.clone()
    };
    watch.acknowledged_comments = Some(Comments {
        at: submission.posted.clone(),
        ids: Some(ids),
    });
    if watch.head.is_none() {
        watch.head = submission.head.clone();
    }
    watch.submitted = Some(submission.clone());
}

/// Complete comment creation activity, kept separate from unrelated PR metadata updates.
#[derive(Default)]
struct Activity {
    comments: Vec<(String, String)>,
    review_heads: HashMap<u64, String>,
}

impl Activity {
    fn at(&self, at: &str) -> Vec<String> {
        let mut ids: Vec<_> = self
            .comments
            .iter()
            .filter(|(time, _)| time == at)
            .map(|(_, id)| id.clone())
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }

    fn latest(&self) -> Option<Comments> {
        let at = &self.comments.iter().max_by_key(|(time, _)| time)?.0;
        Some(Comments {
            at: at.clone(),
            ids: Some(self.at(at)),
        })
    }
}

/// Fetches all three REST collections atomically. Skips records by the user `exclude`. Without `exclude`, skips
/// reviews with an empty body. A failed or malformed page discards the poll.
fn comments(
    worktree: &Path,
    number: u64,
    runner: &dyn Runner,
    exclude: Option<&str>,
) -> Result<Activity, String> {
    let mut activity = Activity::default();
    for (kind, collection, time_field) in [
        (
            "discussion",
            format!("issues/{number}/comments"),
            "created_at",
        ),
        ("inline", format!("pulls/{number}/comments"), "created_at"),
        ("review", format!("pulls/{number}/reviews"), "submitted_at"),
    ] {
        let endpoint = format!("repos/{{owner}}/{{repo}}/{collection}?per_page=100");
        let reply = runner.run(worktree, "gh", &["api", "--paginate", "--slurp", &endpoint])?;
        let pages: Vec<Vec<Value>> =
            serde_json::from_str(&reply).map_err(|error| error.to_string())?;
        for comment in pages.into_iter().flatten() {
            let id = comment
                .get("id")
                .and_then(Value::as_u64)
                .ok_or("comment has no id")?;
            let login = comment
                .get("user")
                .and_then(|user| user.get("login"))
                .and_then(Value::as_str);
            if exclude.is_some_and(|excluded| login == Some(excluded)) {
                continue;
            }
            if kind == "review" {
                // Pending reviews are not submitted comments.
                if comment.get("submitted_at").is_none_or(Value::is_null) {
                    continue;
                }
                if let Some(head) = comment
                    .get("commit_id")
                    .and_then(Value::as_str)
                    .filter(|head| !head.is_empty())
                {
                    activity.review_heads.insert(id, head.to_string());
                }
                if exclude.is_none()
                    && comment
                        .get("body")
                        .and_then(Value::as_str)
                        .is_none_or(|body| body.trim().is_empty())
                {
                    continue;
                }
            }
            let at = comment
                .get(time_field)
                .and_then(Value::as_str)
                .and_then(timestamp)
                .ok_or("comment has no creation time")?;
            activity.comments.push((at, format!("{kind}:{id}")));
        }
    }
    Ok(activity)
}

/// The last comment IDs known before posting. Partial polls never establish a baseline.
pub(super) fn comment_baseline(
    worktree: &Path,
    number: u64,
    runner: &dyn Runner,
) -> Result<Option<Comments>, String> {
    comments(worktree, number, runner, None).map(|activity| activity.latest())
}

/// The PR and the worktree of `entry` when it is a live review session with both.
fn review_pr(entry: &SessionEntry) -> Option<(u64, &str)> {
    let data = entry.data.as_ref()?;

    if data.get("flow").and_then(Value::as_str) != Some("review") {
        return None;
    }

    let number = data
        .get("pr")
        .and_then(Value::as_u64)
        .filter(|pr| *pr > 0)?;
    let worktree = data.get("worktree").and_then(Value::as_str)?;

    Some((number, worktree))
}

/// The worktree and the PR of `entry` when it is a live, done review session whose latest round has an unposted comment.
fn ready_review(store: &dyn Store, entry: &SessionEntry) -> Option<(String, u64)> {
    let (number, worktree) = review_pr(entry)?;
    let data = entry.data.as_ref()?;

    let finalized = data.get("finalized").and_then(Value::as_bool) == Some(true);
    let done = data.get("stage").and_then(Value::as_str) == Some("done");

    if finalized || !done {
        return None;
    }

    let round = data
        .get("round")
        .and_then(Value::as_u64)
        .filter(|round| *round > 0)?;

    let session = SessionRef::new(&entry.org, &entry.repo, &entry.branch, &entry.session).ok()?;
    let files = store.list_files(&session).ok()?;

    let written = files.contains(&format!("round-{round}/submit.md"));
    let posted = files.contains(&format!("round-{round}/submitted.md"));

    (written && !posted).then(|| (worktree.to_string(), number))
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
    use std::collections::{BTreeMap, BTreeSet, VecDeque};
    use std::fs;
    use std::process::{Command, Stdio};

    use jam_factory_store::{Category, FileRead, SessionRef, StoreError};
    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    use serde_json::{Value, json};

    use super::*;
    use crate::server::prs::{LIST_FIELDS, check_prs};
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

        fn list_files(&self, session: &SessionRef) -> Result<Vec<String>, StoreError> {
            Ok(self
                .0
                .iter()
                .find(|entry| entry.session == session.session())
                .and_then(|entry| entry.data.as_ref()?.get("files")?.as_object())
                .map(|files| files.keys().cloned().collect())
                .unwrap_or_default())
        }

        fn read_file(&self, session: &SessionRef, path: &str) -> Result<FileRead, StoreError> {
            self.0
                .iter()
                .find(|entry| entry.session == session.session())
                .and_then(|entry| entry.data.as_ref()?.get("files")?.get(path)?.as_str())
                .map(|text| FileRead {
                    content: text.to_string(),
                    version: "v1".to_string(),
                })
                .ok_or_else(|| StoreError::NotFound(path.to_string()))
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

    /// The main checkouts at its paths, with the GitHub user `me`.
    struct MyRepos(Vec<PathBuf>);

    impl RepoList for MyRepos {
        fn paths(&self) -> Result<Vec<PathBuf>, String> {
            Ok(self.0.clone())
        }

        fn github_user(&self) -> Result<Option<String>, String> {
            Ok(Some("me".to_string()))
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
            own: false,
            submitted: None,
            acknowledged_head: None,
            comments: None,
            acknowledged_comments: None,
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
        listed_by(number, head, "alice")
    }

    /// The `gh pr list` entry of the PR `number` by `author` with the head sha `head`.
    fn listed_by(number: u64, head: &str, author: &str) -> Value {
        json!({
            "number": number,
            "title": format!("PR {number}"),
            "author": { "login": author },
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
            own: false,
            submitted: None,
            acknowledged_head: None,
            comments: None,
            acknowledged_comments: None,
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
    fn a_submitted_review_stays_green_until_new_activity_and_a_local_head_cannot_acknowledge_it() {
        let mut data = serde_json::to_value(watch(Some("bbb"), None)).unwrap();
        data["submitted"] = json!({
            "review": 7, "posted": "2026-12-05T18:02:11Z", "head": "bbb"
        });
        data["acknowledged_head"] = json!("bbb");
        let watches = watching(serde_json::from_value(data).unwrap());
        watches.set_local_head("/m-fix", "aaa");

        assert!(
            watches.notifications().is_empty(),
            "submission acknowledges the reviewed head"
        );
        watches.update(|list| list[0].head = Some("ccc".to_string()));
        assert_eq!(notified(&watches), [42]);
        watches.set_local_head("/m-fix", "ccc");
        assert_eq!(
            notified(&watches),
            [42],
            "a local head is not an acknowledgement"
        );
        assert!(watches.dismiss("/m-fix", 42));
        assert!(watches.notifications().is_empty());
    }

    fn submission(review: u64, head: Option<&str>, posted: &str) -> Submission {
        Submission {
            review,
            head: head.map(str::to_string),
            posted: timestamp(posted).unwrap(),
            comment_ids: None,
        }
    }

    fn posted_record(review: u64, head: Option<&str>, posted: &str) -> String {
        let head = head
            .map(|head| format!("- head: {head}\n"))
            .unwrap_or_default();
        format!(
            "# Submitted\n\n- pr: 12\n- review: {review}\n- posted: {posted}\n{head}\n## Body\n\ntext"
        )
    }

    fn activity_replies(
        head: &str,
        discussion: Value,
        inline: Value,
        reviews: Value,
    ) -> Vec<Reply> {
        vec![
            ok(&json!([listed(12, head)]).to_string()),
            ok(&discussion.to_string()),
            ok(&inline.to_string()),
            ok(&reviews.to_string()),
        ]
    }

    fn own_review() -> Value {
        json!([[{"id": 7, "submitted_at": "2026-12-05T18:02:11Z", "commit_id": "bbb", "body": "Review findings"}]])
    }

    #[test]
    fn a_later_same_second_comment_is_not_acknowledged_by_the_first_poll_or_restart() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            return;
        };
        let repos = FixedRepos(vec![main.clone()]);
        let mut watched = watch_in(&main, &feature, Some("bbb"));
        watched.branch = None;
        let mut submitted = submission(7, Some("bbb"), "2026-12-05T18:02:11Z");
        submitted.comment_ids = Some(vec!["discussion:6".to_string()]);
        apply_submission(&mut watched, &submitted);
        let file = dir.path().join("watches.json");
        let watches = Watches::load(Some(file.clone()));
        watches.update(|list| list.push(watched));
        let poll = |watches: &Watches| {
            watches.set_local_head(&feature.display().to_string(), "bbb");
            watches.poll_github(
                &repos,
                &StubRunner::new(activity_replies(
                    "bbb",
                    json!([[{"id":6,"created_at":"2026-12-05T18:02:11Z"},
                        {"id":8,"created_at":"2026-12-05T18:02:11Z"}]]),
                    json!([[]]),
                    own_review(),
                )),
                &PrCache::default(),
            );
            assert_eq!(notified(watches), [12]);
            assert_eq!(
                watches.list()[0]
                    .acknowledged_comments
                    .as_ref()
                    .unwrap()
                    .ids,
                Some(vec!["discussion:6".to_string(), "review:7".to_string()])
            );
        };

        // The later comment arrives before any poll sees the submitted review.
        poll(&watches);
        let restarted = Watches::load(Some(file));
        poll(&restarted);
    }

    #[test]
    fn recorded_submission_ids_survive_restart_before_the_first_poll() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            return;
        };
        let repos = FixedRepos(vec![main]);
        let record = posted_record(7, Some("bbb"), "2026-12-05T18:02:11Z").replace(
            "\n## Body",
            "\n- comment-ids: [\"discussion:6\",\"inline:5\",\"review:4\"]\n## Body",
        );
        let store = SessionsStore(vec![entry(json!({
            "flow":"review", "pr":12, "worktree":feature, "finalized":true,
            "files":{"round-1/submitted.md":record}
        }))]);
        let scan = || StubRunner::new(vec![ok("bbb"), ok("feature")]);
        let discussion = json!([[{"id":6,"created_at":"2026-12-05T18:02:11Z"}]]);
        let inline = json!([[{"id":5,"created_at":"2026-12-05T18:02:11Z"}]]);
        let reviews = json!([[{"id":4,"submitted_at":"2026-12-05T18:02:11Z","body":"Earlier review"},
            {"id":7,"submitted_at":"2026-12-05T18:02:11Z","body":"Submitted review"}]]);
        // Reconstruct from the submitted record as well as the persisted watch. Both
        // first polls must keep known comments green and report an unknown same-second ID.
        for later_kind in 0..3 {
            let file = dir.path().join(format!("watches-{later_kind}.json"));
            let watches = Watches::load(Some(file.clone()));
            assert!(watches.scan(&store, &repos, &scan()));
            assert!(watches.notifications().is_empty());
            let restarted = Watches::load(Some(file));
            assert!(!restarted.scan(&store, &repos, &scan()));
            let recovered = Watches::load(None);
            assert!(recovered.scan(&store, &repos, &scan()));
            let mut pages = [discussion.clone(), inline.clone(), reviews.clone()];
            recovered.poll_github(
                &repos,
                &StubRunner::new(activity_replies(
                    "bbb",
                    pages[0].clone(),
                    pages[1].clone(),
                    pages[2].clone(),
                )),
                &PrCache::default(),
            );
            assert!(
                recovered.notifications().is_empty(),
                "known activity is acknowledged"
            );
            pages[later_kind][0]
                .as_array_mut()
                .unwrap()
                .push(if later_kind == 2 {
                    json!({"id":8,"submitted_at":"2026-12-05T18:02:11Z","body":"Later review"})
                } else {
                    json!({"id":8,"created_at":"2026-12-05T18:02:11Z"})
                });
            // This is the persisted watch's first complete activity poll.
            restarted.poll_github(
                &repos,
                &StubRunner::new(activity_replies(
                    "bbb",
                    pages[0].clone(),
                    pages[1].clone(),
                    pages[2].clone(),
                )),
                &PrCache::default(),
            );
            assert_eq!(notified(&restarted), [12], "collection {later_kind}");
        }
    }

    #[test]
    fn legacy_watch_files_load_with_the_original_commit_notification_rule() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("watches.json");
        fs::write(&file, r#"{"watches":[{"repo":"/m","number":42,"worktree":"/m-fix","head":"bbb","dismissed":null}]}"#).unwrap();
        let watches = Watches::load(Some(file));
        watches.set_local_head("/m-fix", "aaa");

        assert_eq!(notified(&watches), [42]);
        assert!(watches.reviewed().is_empty());
        assert!(watches.list()[0].submitted.is_none());
    }

    #[test]
    fn finalized_rounds_choose_the_latest_posted_review_and_dismissal_survives_restart() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            return;
        };
        let repos = FixedRepos(vec![main.clone()]);
        let old = entry(
            json!({"flow":"review", "pr":12, "worktree":feature, "finalized":true,
            "files": {"round-9/submitted.md": posted_record(7, Some("aaa"), "2026-12-05T18:02:11Z")}}),
        );
        let mut latest = entry(
            json!({"flow":"review", "pr":12, "worktree":feature, "finalized":true,
            "files": {
                "round-1/submitted.md": posted_record(9, Some("bbb"), "2026-12-05T18:04:11Z"),
                "round-2/submitted.md": posted_record(8, Some("aaa"), "2026-12-05T18:03:11Z"),
                "round-3/submitted.md": "- pr: 12\n- posted: invalid"
            }}),
        );
        latest.session = "session-20261206-1555-22bc7d5".to_string();
        let mut unsubmitted = entry(
            json!({"flow":"review", "pr":12, "worktree":feature, "stage":"done", "round":10}),
        );
        unsubmitted.session = "session-20261206-1556-33cd8e6".to_string();
        let store = SessionsStore(vec![latest, unsubmitted, old]);
        let file = dir.path().join("watches.json");
        let watches = Watches::load(Some(file.clone()));
        let local = || StubRunner::new(vec![ok("ccc"), ok("feature")]);

        assert!(watches.scan(&store, &repos, &local()));
        assert_eq!(watches.list()[0].submitted.as_ref().unwrap().review, 9);
        assert_eq!(watches.reviewed().len(), 1);
        watches.update(|list| list[0].head = Some("ccc".to_string()));
        assert_eq!(
            notified(&watches),
            [12],
            "a refreshed local head is not acknowledgement"
        );
        assert!(watches.dismiss(&feature.display().to_string(), 12));
        let dismissed = watches.list();

        let reloaded = Watches::load(Some(file));
        assert!(!reloaded.scan(&store, &repos, &local()));
        assert_eq!(reloaded.list(), dismissed);
        assert!(reloaded.notifications().is_empty());
        assert_eq!(reloaded.reviewed().len(), 1);
        reloaded.update(|list| list[0].head = Some("ddd".to_string()));
        assert_eq!(notified(&reloaded), [12]);
    }

    #[test]
    fn submission_commit_dismiss_comment_and_resubmission_keep_the_reviewed_identity() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            return;
        };
        let repos = FixedRepos(vec![main.clone()]);
        let mut watched = watch_in(&main, &feature, Some("bbb"));
        watched.branch = None;
        apply_submission(
            &mut watched,
            &submission(7, Some("bbb"), "2026-12-05T18:02:11Z"),
        );
        let file = dir.path().join("watches.json");
        let watches = Watches::load(Some(file.clone()));
        watches.update(|list| list.push(watched));
        watches.set_local_head(&feature.display().to_string(), "bbb");
        let poll = |head, discussion, reviews| {
            watches.poll_github(
                &repos,
                &StubRunner::new(activity_replies(head, discussion, json!([[]]), reviews)),
                &PrCache::default(),
            )
        };

        poll("bbb", json!([[]]), own_review());
        assert!(
            watches.notifications().is_empty(),
            "the submitted review is acknowledged"
        );
        poll("ccc", json!([[]]), own_review());
        assert_eq!(notified(&watches), [12]);
        assert_eq!(watches.reviewed().len(), 1);
        assert!(watches.dismiss(&feature.display().to_string(), 12));
        assert!(watches.notifications().is_empty());
        let discussion = json!([[{"id":1,"created_at":"2026-12-05T18:03:00Z"}]]);
        poll("ccc", discussion.clone(), own_review());
        assert_eq!(notified(&watches), [12]);
        watches.set_local_head(&feature.display().to_string(), "ccc");
        assert_eq!(
            notified(&watches),
            [12],
            "comment-only activity survives a local head"
        );
        assert!(watches.dismiss(&feature.display().to_string(), 12));
        assert!(watches.notifications().is_empty());
        // IDs allow another comment in the same timestamp to notify after dismissal.
        poll(
            "ccc",
            json!([[{"id":1,"created_at":"2026-12-05T18:03:00Z"},{"id":2,"created_at":"2026-12-05T18:03:00Z"}]]),
            own_review(),
        );
        assert_eq!(notified(&watches), [12]);
        watches.update(|list| {
            apply_submission(
                &mut list[0],
                &submission(8, Some("ccc"), "2026-12-05T18:04:00Z"),
            )
        });
        poll(
            "ccc",
            discussion,
            json!([[{"id":8,"submitted_at":"2026-12-05T18:04:00Z","commit_id":"ccc","body":"Later findings"}]]),
        );
        assert!(watches.notifications().is_empty());
        let restarted = Watches::load(Some(file));
        assert!(restarted.notifications().is_empty());
        assert_eq!(restarted.reviewed().len(), 1);
        assert_eq!(
            restarted.list()[0].acknowledged_head.as_deref(),
            Some("ccc")
        );
        let response: Value = serde_json::from_slice(&get(&restarted).body).unwrap();
        assert_eq!(response["reviewed"][0]["number"], 12);
    }

    #[test]
    fn all_comment_collections_notify_on_the_current_head_and_request_all_pages() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            return;
        };
        let repos = FixedRepos(vec![main.clone()]);
        for kind in 0..3 {
            let mut watched = watch_in(&main, &feature, Some("bbb"));
            watched.branch = None;
            apply_submission(
                &mut watched,
                &submission(7, Some("bbb"), "2026-12-05T18:02:11Z"),
            );
            let watches = watching(watched);
            watches.set_local_head(&feature.display().to_string(), "bbb");
            let mut pages = [json!([[]]), json!([[]]), own_review()];
            pages[kind] = if kind == 2 {
                json!([[], [{"id":8,"submitted_at":"2026-12-05T18:03:00Z","commit_id":"bbb","body":"Please explain this change"}]])
            } else {
                json!([[], [{"id":8,"created_at":"2026-12-05T18:03:00Z"}]])
            };
            let runner = StubRunner::new(activity_replies(
                "bbb",
                pages[0].clone(),
                pages[1].clone(),
                pages[2].clone(),
            ));
            watches.poll_github(&repos, &runner, &PrCache::default());
            assert_eq!(notified(&watches), [12], "collection {kind}");
            for call in &runner.calls()[1..] {
                assert_eq!(&call.2[..3], &["api", "--paginate", "--slurp"]);
                assert!(call.2[3].ends_with("?per_page=100"));
            }
        }
    }

    #[test]
    fn incomplete_comment_polls_preserve_state_and_metadata_changes_are_not_comments() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            return;
        };
        let repos = FixedRepos(vec![main.clone()]);
        let mut watched = watch_in(&main, &feature, Some("bbb"));
        watched.branch = None;
        apply_submission(
            &mut watched,
            &submission(7, Some("bbb"), "2026-12-05T18:02:11Z"),
        );
        let watches = watching(watched);
        watches.poll_github(
            &repos,
            &StubRunner::new(activity_replies(
                "bbb",
                json!([[]]),
                json!([[]]),
                own_review(),
            )),
            &PrCache::default(),
        );
        let before = watches.list();
        for reply in [err("offline"), ok("not JSON"), ok(r#"[[{"id":8}]]"#)] {
            let runner = StubRunner::new(vec![
                ok(&json!([listed(12, "bbb")]).to_string()),
                ok(r#"[[{"id":1,"created_at":"2026-12-05T18:03:00Z"}]]"#),
                reply,
            ]);
            watches.poll_github(&repos, &runner, &PrCache::default());
            assert_eq!(watches.list(), before, "partial activity is not accepted");
        }
        let mut updated = listed(12, "bbb");
        updated["updatedAt"] = json!("2026-12-05T18:59:00Z");
        let runner = StubRunner::new(vec![
            ok(&json!([updated]).to_string()),
            ok("[[]]"),
            ok("[[]]"),
            ok(&json!([[{"id":7,"submitted_at":"2026-12-05T18:02:11Z","commit_id":"bbb","body":"Findings"},
                {"id":8,"submitted_at":"2026-12-05T18:59:00Z","commit_id":"bbb","body":"","state":"APPROVED"},
                {"id":9,"submitted_at":null,"commit_id":"bbb","body":"Draft","state":"PENDING"}]]).to_string()),
        ]);
        watches.poll_github(&repos, &runner, &PrCache::default());
        assert!(watches.notifications().is_empty());
    }

    #[test]
    fn a_legacy_submission_resolves_its_reviewed_commit_without_acknowledging_the_current_head() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            return;
        };
        let mut watched = watch_in(&main, &feature, Some("ccc"));
        watched.branch = None;
        apply_submission(&mut watched, &submission(7, None, "2026-12-05T18:02:11Z"));
        let watches = watching(watched);
        watches.set_local_head(&feature.display().to_string(), "ccc");
        watches.poll_github(
            &FixedRepos(vec![main]),
            &StubRunner::new(activity_replies(
                "ccc",
                json!([[]]),
                json!([[]]),
                own_review(),
            )),
            &PrCache::default(),
        );

        assert_eq!(watches.list()[0].acknowledged_head.as_deref(), Some("bbb"));
        assert_eq!(notified(&watches), [12]);
    }

    fn legacy_dismissal_survives_submission_recovery(reviewed_head: Option<&str>) {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            return;
        };
        let repos = FixedRepos(vec![main.clone()]);
        let file = dir.path().join("watches.json");
        fs::write(
            &file,
            json!({"watches":[{
                "repo":main, "number":12, "worktree":feature, "branch":"feature",
                "head":"ccc", "dismissed":"ccc", "ended":false
            }]})
            .to_string(),
        )
        .unwrap();
        let mut store = SessionsStore(vec![entry(json!({
            "flow":"review", "pr":12, "worktree":feature, "finalized":true,
            "files":{"round-1/submitted.md":posted_record(7, reviewed_head, "2026-12-05T18:02:11Z")}
        }))]);
        let local = || StubRunner::new(vec![ok("ccc"), ok("feature"), err("not ancestor")]);
        let poll = |watches: &Watches, head, reviews| {
            watches.poll_github(
                &repos,
                &StubRunner::new(activity_replies(head, json!([[]]), json!([[]]), reviews)),
                &PrCache::default(),
            );
        };
        let watches = Watches::load(Some(file.clone()));

        assert!(watches.scan(&store, &repos, &local()));
        assert_eq!(watches.reviewed().len(), 1);
        assert!(watches.notifications().is_empty());
        assert_eq!(watches.list()[0].acknowledged_head.as_deref(), Some("ccc"));

        // Restart before resolving the historical review's possibly missing commit.
        let restarted = Watches::load(Some(file.clone()));
        assert!(!restarted.scan(&store, &repos, &local()));
        poll(&restarted, "ccc", own_review());
        let recovered = restarted.list();
        assert_eq!(
            recovered[0].submitted.as_ref().unwrap().head.as_deref(),
            Some("bbb")
        );
        assert_eq!(recovered[0].acknowledged_head.as_deref(), Some("ccc"));
        assert!(restarted.notifications().is_empty());
        assert!(!restarted.scan(&store, &repos, &local()));

        let restarted = Watches::load(Some(file.clone()));
        assert!(!restarted.scan(&store, &repos, &local()));
        assert_eq!(restarted.list(), recovered);
        assert_eq!(restarted.reviewed().len(), 1);
        assert!(restarted.notifications().is_empty());
        poll(&restarted, "ddd", own_review());
        assert_eq!(notified(&restarted), [12]);

        store.0[0].data.as_mut().unwrap()["files"]["round-2/submitted.md"] =
            json!(posted_record(8, Some("ddd"), "2026-12-05T18:04:00Z"));
        assert!(restarted.scan(&store, &repos, &local()));
        poll(
            &restarted,
            "ddd",
            json!([[{"id":8,"submitted_at":"2026-12-05T18:04:00Z","commit_id":"ddd","body":"Later findings"}]]),
        );
        assert_eq!(
            restarted.list()[0].acknowledged_head.as_deref(),
            Some("ddd")
        );
        assert!(restarted.notifications().is_empty());

        let restarted = Watches::load(Some(file));
        assert!(!restarted.scan(&store, &repos, &local()));
        assert_eq!(restarted.reviewed().len(), 1);
        assert!(restarted.notifications().is_empty());
    }

    #[test]
    fn a_legacy_dismissal_survives_importing_a_submission_with_a_stored_head() {
        legacy_dismissal_survives_submission_recovery(Some("bbb"));
    }

    #[test]
    fn a_legacy_dismissal_survives_resolving_a_submission_without_a_stored_head() {
        legacy_dismissal_survives_submission_recovery(None);
    }

    #[test]
    fn a_first_new_submission_replaces_a_legacy_dismissal() {
        for reviewed_head in [Some("ddd"), None] {
            let mut watched = watch(Some("ddd"), Some("ccc"));
            apply_submission(
                &mut watched,
                &submission(8, reviewed_head, "2026-12-05T18:04:00Z"),
            );
            let watches = watching(watched);
            watches.just_submitted("/m-fix", 42, Some("ddd"));

            assert_eq!(
                watches.list()[0].acknowledged_head.as_deref(),
                reviewed_head
            );
            watches.set_local_head("/m-fix", "ddd");
            assert!(watches.notifications().is_empty());
        }
    }

    #[test]
    fn a_legacy_dismissal_with_no_comments_tracks_the_first_later_comment() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            return;
        };
        let repos = FixedRepos(vec![main.clone()]);
        let mut watched = watch_in(&main, &feature, Some("bbb"));
        watched.branch = None;
        watched.dismissed = Some("bbb".to_string());
        let watches = watching(watched);
        watches.set_local_head(&feature.display().to_string(), "bbb");
        watches.poll_github(
            &repos,
            &StubRunner::new(activity_replies(
                "bbb",
                json!([[]]),
                json!([[]]),
                json!([[]]),
            )),
            &PrCache::default(),
        );
        assert!(watches.list()[0].acknowledged_comments.is_some());
        let later = (chrono::Utc::now() + chrono::Duration::seconds(1)).to_rfc3339();
        watches.poll_github(
            &repos,
            &StubRunner::new(activity_replies(
                "bbb",
                json!([[{"id":1,"created_at":later}]]),
                json!([[]]),
                json!([[]]),
            )),
            &PrCache::default(),
        );

        assert_eq!(notified(&watches), [12]);
        assert!(watches.reviewed().is_empty());
    }

    #[test]
    fn a_finalized_review_cannot_claim_a_worktree_that_changed_branch() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            return;
        };
        git(&feature, &["checkout", "-q", "-b", "other"]);
        let store = SessionsStore(vec![entry(
            json!({"flow":"review", "pr":12, "worktree":feature,"finalized":true,
            "files":{"round-1/submitted.md":posted_record(7, Some("bbb"), "2026-12-05T18:02:11Z")}}),
        )]);
        let watches = Watches::load(None);
        assert!(!watches.scan(
            &store,
            &FixedRepos(vec![main]),
            &StubRunner::new(Vec::new())
        ));
        assert!(watches.list().is_empty());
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
        let dismissed = watches.list();
        assert_eq!(dismissed[0].dismissed.as_deref(), Some("bbb"));
        assert!(dismissed[0].acknowledged_comments.is_some());
        assert_eq!(Watches::load(Some(file)).list(), dismissed);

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
        assert_eq!(watches.list()[0].dismissed.as_deref(), Some("bbb"));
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
            json!({ "flow": "review", "pr": 12, "worktree": feature, "finalized": true }),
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
        let store = SessionsStore(vec![entry(
            json!({ "flow": "review", "pr": 12, "worktree": feature }),
        )]);
        let without_user = FixedRepos(vec![main.clone()]);
        let with_user = MyRepos(vec![main.clone()]);
        let cases: [(&str, &dyn RepoList); 2] = [
            ("without a user", &without_user),
            ("with a user", &with_user),
        ];

        for (case, repos) in cases {
            let watches = Watches::load(None);

            assert!(
                watches.scan(&store, repos, &StubRunner::new(Vec::new())),
                "{case}"
            );

            let merged = json!({ "state": "MERGED" }).to_string();
            let runner = StubRunner::new(vec![ok("[]"), ok(&merged)]);
            watches.poll_github(repos, &runner, &PrCache::default());

            let ended = Watch {
                ended: true,
                ..watch_in(&main, &feature, None)
            };

            assert_eq!(watches.list(), vec![ended.clone()], "{case}");

            assert!(
                !watches.scan(&store, repos, &StubRunner::new(Vec::new())),
                "{case}"
            );
            assert_eq!(watches.list(), vec![ended.clone()], "{case}");

            let runner = StubRunner::new(vec![ok("[]")]);
            watches.poll_github(repos, &runner, &PrCache::default());

            assert_eq!(watches.list(), vec![ended], "{case}");
            assert_eq!(runner.calls(), [list_call(&main)], "{case}");
            assert!(
                !watches.dismiss(&feature.display().to_string(), 12),
                "{case}"
            );
        }
    }

    #[test]
    fn a_reopened_pr_revives_its_watch() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let without_user = FixedRepos(vec![main.clone()]);
        let with_user = MyRepos(vec![main.clone()]);
        let cases: [(&str, &dyn RepoList); 2] = [
            ("without a user", &without_user),
            ("with a user", &with_user),
        ];

        for (case, repos) in cases {
            let watches = watching(Watch {
                ended: true,
                ..watch_in(&main, &feature, Some("bbb"))
            });
            let runner = StubRunner::new(vec![ok(&json!([listed(12, "ccc")]).to_string())]);

            watches.poll_github(repos, &runner, &PrCache::default());

            assert_eq!(runner.calls(), [list_call(&main)], "{case}");

            let query = dismiss_query(&feature.display().to_string(), "12");
            let response = get_watch(&watches, &watch_target(&query));

            assert_eq!(response.status, 200, "{case}");
            assert_eq!(
                serde_json::from_slice::<Value>(&response.body).unwrap(),
                json!({ "head": "ccc", "ended": false }),
                "{case}"
            );
        }
    }

    #[test]
    fn an_ended_own_watch_is_not_polled_without_a_user() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let watches = watching(Watch {
            ended: true,
            own: true,
            ..watch_in(&main, &feature, Some("bbb"))
        });
        let runner = StubRunner::new(Vec::new());

        watches.poll_github(&FixedRepos(vec![main]), &runner, &PrCache::default());

        assert!(runner.calls().is_empty());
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
            json!({ "notifications": [{ "repo": "/m", "number": 42, "worktree": "/m-fix", "head": "bbb" }], "reviewed": [], "own": [], "toSubmit": [], "newPrs": [] })
        );
    }

    #[test]
    fn notifications_carry_new_prs() {
        let repos = FixedRepos(vec![PathBuf::from("/m")]);
        let main = repos::find_main(&repos, Path::new("/m")).unwrap();
        let runner = StubRunner::new(vec![
            ok(&json!([listed(1, "aaa")]).to_string()),
            ok(&json!([listed(1, "aaa"), listed(2, "bbb")]).to_string()),
        ]);
        let cache = PrCache::default();

        check_prs(&main, Some("me"), &runner, &cache).unwrap();
        check_prs(&main, Some("me"), &runner, &cache).unwrap();

        let response = get_with(&Watches::load(None), &cache);

        assert_eq!(response.status, 200);
        assert_eq!(
            serde_json::from_slice::<Value>(&response.body).unwrap(),
            json!({ "notifications": [], "reviewed": [], "own": [], "toSubmit": [], "newPrs": [{ "repo": "/m", "numbers": [2] }] })
        );
    }

    #[test]
    fn the_watch_poll_never_marks_new_prs() {
        /// The main checkout `/m` with background polling off, and the GitHub user `me`.
        struct UnpolledRepos;

        impl RepoList for UnpolledRepos {
            fn paths(&self) -> Result<Vec<PathBuf>, String> {
                Ok(vec![PathBuf::from("/m")])
            }

            fn github_user(&self) -> Result<Option<String>, String> {
                Ok(Some("me".to_string()))
            }

            fn poll_intervals(&self) -> Result<BTreeMap<PathBuf, Option<Duration>>, String> {
                Ok(BTreeMap::from([(PathBuf::from("/m"), None)]))
            }
        }

        let watches = Watches::load(None);
        let runner = StubRunner::new(vec![
            ok(&json!([listed(1, "aaa")]).to_string()),
            ok(&json!([listed(1, "aaa"), listed(2, "bbb")]).to_string()),
        ]);
        let cache = PrCache::default();

        watches.poll_github(&UnpolledRepos, &runner, &cache);
        watches.poll_github(&UnpolledRepos, &runner, &cache);

        assert_eq!(cache.list("/m").map(|prs| prs.len()), Some(2));
        assert_eq!(cache.new_prs(), vec![]);
        assert_eq!(cache.listed_at("/m"), None);
    }

    #[test]
    fn the_watch_poll_skips_a_hidden_repo() {
        /// The hidden main checkout `/m`, and the GitHub user `me`.
        struct HiddenRepos;

        impl RepoList for HiddenRepos {
            fn paths(&self) -> Result<Vec<PathBuf>, String> {
                Ok(vec![PathBuf::from("/m")])
            }

            fn github_user(&self) -> Result<Option<String>, String> {
                Ok(Some("me".to_string()))
            }

            fn hidden(&self) -> Result<BTreeSet<PathBuf>, String> {
                Ok(BTreeSet::from([PathBuf::from("/m")]))
            }
        }

        let runner = StubRunner::new(vec![]);

        Watches::load(None).poll_github(&HiddenRepos, &runner, &PrCache::default());

        assert!(runner.calls().is_empty());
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
            acknowledged_head: Some("bbb".to_string()),
            acknowledged_comments: watches.list()[0].acknowledged_comments.clone(),
            ..watch_in(&main, &feature, Some("bbb"))
        };

        assert_eq!(watches.list(), vec![dismissed.clone()]);
        assert_eq!(watches.notifications(), vec![]);
        assert_eq!(Watches::load(Some(file)).list(), vec![dismissed]);
    }

    /// The issue or review comment `id` by `login`, created at `at`.
    fn comment_by(login: &str, id: u64, at: &str) -> Value {
        json!({ "id": id, "created_at": at, "user": { "login": login } })
    }

    /// The review `id` by `login` with a body, submitted at `at`.
    fn review_by(login: &str, id: u64, at: &str) -> Value {
        json!({ "id": id, "submitted_at": at, "commit_id": "bbb", "body": "Findings", "user": { "login": login } })
    }

    /// Builds an approval with no body. It has `id`, author `login` and time `at`.
    fn approval_by(login: &str, id: u64, at: &str) -> Value {
        json!({ "id": id, "state": "APPROVED", "submitted_at": at, "body": "", "user": { "login": login } })
    }

    /// The empty discussion, inline and review pages.
    fn no_activity() -> [Value; 3] {
        [json!([[]]), json!([[]]), json!([[]])]
    }

    /// Polls `main` as the GitHub user `me`. PR 12 is by `me` at `head`. `pages` holds the discussion, inline and review pages.
    fn poll_own(watches: &Watches, main: &Path, head: &str, pages: [Value; 3]) {
        let mut replies = vec![ok(&json!([listed_by(12, head, "me")]).to_string())];
        replies.extend(pages.iter().map(|page| ok(&page.to_string())));

        watches.poll_github(
            &MyRepos(vec![main.to_path_buf()]),
            &StubRunner::new(replies),
            &PrCache::default(),
        );
    }

    /// Scans `watches` with the HEAD `bbb` and the branch `feature` in each worktree.
    fn scan_feature(watches: &Watches, main: &Path) {
        let runner = StubRunner::new(vec![ok("bbb"), ok("feature")]);

        watches.scan(
            &SessionsStore(Vec::new()),
            &MyRepos(vec![main.to_path_buf()]),
            &runner,
        );
    }

    /// The own mark of the PR 12 of `main` in `feature`.
    fn own_mark(main: &Path, feature: &Path) -> OwnNotification {
        OwnNotification {
            repo: main.display().to_string(),
            number: 12,
            worktree: feature.display().to_string(),
        }
    }

    #[test]
    fn an_own_pr_registers_an_own_watch_without_a_mark() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let file = dir.path().join("watches.json");
        let watches = Watches::load(Some(file.clone()));
        let earlier = comment_by("alice", 1, "2026-12-05T18:02:11Z");

        poll_own(
            &watches,
            &main,
            "bbb",
            [json!([[earlier]]), json!([[]]), json!([[]])],
        );
        scan_feature(&watches, &main);

        let seen = Comments {
            at: timestamp("2026-12-05T18:02:11Z").unwrap(),
            ids: Some(vec!["discussion:1".to_string()]),
        };
        let own = Watch {
            own: true,
            comments: Some(seen.clone()),
            acknowledged_comments: Some(seen),
            ..watch_in(&main, &feature, Some("bbb"))
        };

        assert_eq!(watches.list(), vec![own.clone()]);
        assert_eq!(parsed(&file)["watches"][0]["own"], true);
        assert_eq!(Watches::load(Some(file)).list(), vec![own]);
        assert_eq!(watches.own_notifications(), vec![]);
        assert_eq!(watches.notifications(), vec![]);
    }

    #[test]
    fn a_comment_by_someone_else_marks_an_own_watch() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let earlier = comment_by("alice", 1, "2026-12-05T18:02:11Z");
        let later = [
            comment_by("alice", 2, "2026-12-05T18:03:00Z"),
            comment_by("alice", 2, "2026-12-05T18:03:00Z"),
            review_by("alice", 2, "2026-12-05T18:03:00Z"),
        ];

        for kind in 0..3 {
            let watches = Watches::load(None);
            let mut pages = [json!([[earlier.clone()]]), json!([[]]), json!([[]])];

            poll_own(&watches, &main, "bbb", pages.clone());
            scan_feature(&watches, &main);

            assert_eq!(watches.own_notifications(), vec![], "collection {kind}");

            pages[kind][0]
                .as_array_mut()
                .unwrap()
                .push(later[kind].clone());
            poll_own(&watches, &main, "bbb", pages);

            assert_eq!(
                watches.own_notifications(),
                vec![own_mark(&main, &feature)],
                "collection {kind}"
            );
        }
    }

    #[test]
    fn an_approval_without_a_body_marks_an_own_watch() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let watches = Watches::load(None);
        let discussion = json!([[comment_by("alice", 1, "2026-12-05T18:02:11Z")]]);
        let earlier = approval_by("alice", 7, "2026-12-05T18:02:11Z");
        let mine = approval_by("me", 8, "2026-12-05T18:03:00Z");
        let alice = approval_by("alice", 9, "2026-12-05T18:04:00Z");
        let bob = approval_by("bob", 10, "2026-12-05T18:04:00Z");
        let poll = |reviews: Value| {
            poll_own(
                &watches,
                &main,
                "bbb",
                [discussion.clone(), json!([[]]), reviews],
            );
        };

        poll(json!([[earlier.clone()]]));
        scan_feature(&watches, &main);

        assert_eq!(
            watches.list()[0].acknowledged_comments,
            Some(Comments {
                at: timestamp("2026-12-05T18:02:11Z").unwrap(),
                ids: Some(strings(&["discussion:1", "review:7"])),
            })
        );
        assert_eq!(watches.own_notifications(), vec![]);

        poll(json!([[earlier.clone(), mine.clone()]]));

        assert_eq!(watches.own_notifications(), vec![]);

        poll(json!([[earlier.clone(), mine.clone(), alice.clone()]]));

        assert_eq!(watches.own_notifications(), vec![own_mark(&main, &feature)]);

        assert!(watches.dismiss(&feature.display().to_string(), 12));
        poll(json!([[earlier.clone(), mine.clone(), alice.clone()]]));

        assert_eq!(watches.own_notifications(), vec![]);

        poll(json!([[earlier, mine, alice, bob]]));

        assert_eq!(watches.own_notifications(), vec![own_mark(&main, &feature)]);
    }

    #[test]
    fn the_users_own_comments_and_reviews_never_mark_an_own_watch() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, _)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };

        // The user's activity is the latest before the watch exists.
        let watches = Watches::load(None);
        let before = [
            json!([[
                comment_by("alice", 1, "2026-12-05T18:02:11Z"),
                comment_by("me", 2, "2026-12-05T18:05:00Z")
            ]]),
            json!([[]]),
            json!([[review_by("me", 3, "2026-12-05T18:06:00Z")]]),
        ];

        poll_own(&watches, &main, "bbb", before);
        scan_feature(&watches, &main);

        assert_eq!(watches.own_notifications(), vec![]);

        let after = [
            json!([[
                comment_by("alice", 1, "2026-12-05T18:02:11Z"),
                comment_by("me", 2, "2026-12-05T18:05:00Z"),
                comment_by("me", 4, "2026-12-05T18:07:00Z")
            ]]),
            json!([[comment_by("me", 5, "2026-12-05T18:08:00Z")]]),
            json!([[
                review_by("me", 3, "2026-12-05T18:06:00Z"),
                review_by("me", 6, "2026-12-05T18:09:00Z")
            ]]),
        ];

        poll_own(&watches, &main, "bbb", after);

        assert_eq!(watches.own_notifications(), vec![]);

        // The user's activity is the only activity, before and after the watch exists.
        let watches = Watches::load(None);
        let later = (chrono::Utc::now() + chrono::Duration::seconds(1)).to_rfc3339();

        poll_own(
            &watches,
            &main,
            "bbb",
            [
                json!([[comment_by("me", 1, "2026-12-05T18:02:11Z")]]),
                json!([[]]),
                json!([[]]),
            ],
        );
        scan_feature(&watches, &main);
        poll_own(
            &watches,
            &main,
            "bbb",
            [
                json!([[
                    comment_by("me", 1, "2026-12-05T18:02:11Z"),
                    comment_by("me", 2, &later)
                ]]),
                json!([[comment_by("me", 3, &later)]]),
                json!([[review_by("me", 4, &later)]]),
            ],
        );

        assert_eq!(
            watches.list()[0]
                .acknowledged_comments
                .as_ref()
                .unwrap()
                .ids,
            Some(vec![])
        );
        assert_eq!(watches.own_notifications(), vec![]);
    }

    #[test]
    fn own_watches_ignore_commits_and_stay_out_of_review_lists() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, _)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let watches = Watches::load(None);

        poll_own(&watches, &main, "bbb", no_activity());
        scan_feature(&watches, &main);
        poll_own(&watches, &main, "ccc", no_activity());
        scan_feature(&watches, &main);

        assert_eq!(watches.list()[0].head.as_deref(), Some("ccc"));
        assert_eq!(watches.notifications(), vec![]);
        assert_eq!(watches.reviewed(), vec![]);
        assert_eq!(watches.own_notifications(), vec![]);
    }

    #[test]
    fn dismiss_clears_an_own_mark() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let watches = Watches::load(None);
        let earlier = comment_by("alice", 1, "2026-12-05T18:02:11Z");
        let later = comment_by("alice", 2, "2026-12-05T18:03:00Z");
        let first = [json!([[earlier.clone()]]), json!([[]]), json!([[]])];
        let pages = [json!([[earlier, later]]), json!([[]]), json!([[]])];

        poll_own(&watches, &main, "bbb", first);
        scan_feature(&watches, &main);
        poll_own(&watches, &main, "bbb", pages.clone());

        assert_eq!(watches.own_notifications(), vec![own_mark(&main, &feature)]);
        assert!(watches.dismiss(&feature.display().to_string(), 12));
        assert_eq!(watches.own_notifications(), vec![]);

        poll_own(&watches, &main, "bbb", pages);

        assert_eq!(watches.own_notifications(), vec![]);
    }

    #[test]
    fn a_merged_own_pr_ends_its_watch() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let watches = Watches::load(None);

        poll_own(&watches, &main, "bbb", no_activity());

        let merged = json!({ "state": "MERGED" }).to_string();
        let runner = StubRunner::new(vec![ok("[]"), ok(&merged)]);
        watches.poll_github(&MyRepos(vec![main.clone()]), &runner, &PrCache::default());

        assert!(watches.list()[0].own);
        assert!(watches.list()[0].ended);
        assert_eq!(
            runner.calls(),
            [
                list_call(&main),
                gh_call(&main, &["pr", "view", "12", "--json", "state"]),
            ]
        );
        assert!(!watches.dismiss(&feature.display().to_string(), 12));
    }

    #[test]
    fn a_watches_file_without_own_loads_as_review_watches() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("watches.json");
        fs::write(&file, r#"{"watches":[{"repo":"/m","number":42,"worktree":"/m-fix","head":"bbb","dismissed":null}]}"#).unwrap();
        let watches = Watches::load(Some(file));
        watches.set_local_head("/m-fix", "aaa");

        assert!(!watches.list()[0].own);
        assert_eq!(notified(&watches), [42]);
        assert_eq!(watches.own_notifications(), vec![]);
    }

    #[test]
    fn get_lists_own_marks() {
        let comments = |time: &str, id: &str| Comments {
            at: timestamp(time).unwrap(),
            ids: Some(vec![id.to_string()]),
        };
        let watches = watching(Watch {
            own: true,
            comments: Some(comments("2026-12-05T18:03:00Z", "discussion:2")),
            acknowledged_comments: Some(comments("2026-12-05T18:02:11Z", "discussion:1")),
            ..watch(Some("bbb"), None)
        });
        watches.set_local_head("/m-fix", "aaa");

        let response = get(&watches);

        assert_eq!(response.status, 200);
        assert_eq!(
            serde_json::from_slice::<Value>(&response.body).unwrap(),
            json!({ "notifications": [], "reviewed": [], "own": [{ "repo": "/m", "number": 42, "worktree": "/m-fix" }], "toSubmit": [], "newPrs": [] })
        );
    }

    /// The `session.json` content of the review of PR 12 in `feature` at `stage` and round 2, with the files `files`.
    fn review_data(feature: &Path, stage: &str, files: &[&str]) -> Value {
        let files: BTreeMap<&str, &str> = files.iter().map(|file| (*file, "")).collect();

        json!({
            "flow": "review", "pr": 12, "worktree": feature, "stage": stage, "round": 2, "files": files
        })
    }

    /// Scans `watches` with one session that holds `data`, and with `branch` in each worktree.
    fn scan_session(watches: &Watches, main: &Path, data: Value, branch: &str) {
        watches.scan(
            &SessionsStore(vec![entry(data)]),
            &FixedRepos(vec![main.to_path_buf()]),
            &StubRunner::new(vec![ok("bbb"), ok(branch)]),
        );
    }

    #[test]
    fn a_done_round_with_an_unposted_comment_is_to_submit() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let ready = || review_data(&feature, "done", &["round-2/submit.md"]);
        let expected = || {
            vec![ToSubmit {
                repo: main.display().to_string(),
                number: 12,
                worktree: feature.display().to_string(),
            }]
        };

        let watches = Watches::load(None);
        scan_session(&watches, &main, ready(), "feature");

        assert_eq!(watches.to_submit(), expected());

        let reply: Value = serde_json::from_slice(&get(&watches).body).unwrap();
        assert_eq!(
            reply["toSubmit"],
            json!([{ "repo": main, "number": 12, "worktree": feature }])
        );

        assert!(watches.dismiss(&feature.display().to_string(), 12));
        assert_eq!(watches.to_submit(), expected(), "a dismissal keeps it");

        scan_session(&watches, &main, ready(), "other");
        assert_eq!(watches.to_submit(), vec![], "on another branch");

        let mut finalized = ready();
        finalized["finalized"] = json!(true);
        let mut build = ready();
        build["flow"] = json!("build");
        let mut unstarted = review_data(&feature, "done", &["round-0/submit.md"]);
        unstarted["round"] = json!(0);

        for (case, data) in [
            (
                "a posted comment",
                review_data(
                    &feature,
                    "done",
                    &["round-2/submit.md", "round-2/submitted.md"],
                ),
            ),
            (
                "no comment",
                review_data(&feature, "done", &["round-2/report.md"]),
            ),
            (
                "an older round",
                review_data(
                    &feature,
                    "done",
                    &["round-1/submit.md", "round-2/report.md"],
                ),
            ),
            (
                "a running round",
                review_data(&feature, "verify", &["round-2/submit.md"]),
            ),
            ("a finalized session", finalized),
            ("a build session", build),
            ("round 0", unstarted),
        ] {
            scan_session(&watches, &main, ready(), "feature");
            assert_eq!(watches.to_submit(), expected(), "before {case}");

            scan_session(&watches, &main, data, "feature");
            assert_eq!(watches.to_submit(), vec![], "{case}");
        }

        scan_session(&watches, &main, ready(), "feature");
        watches.update(|list| list[0].ended = true);

        assert_eq!(watches.to_submit(), vec![], "an ended watch");
    }

    #[test]
    fn an_own_watch_can_be_to_submit() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, feature)) = checkouts(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let watches = watching(Watch {
            own: true,
            ..watch_in(&main, &feature, None)
        });

        let data = review_data(&feature, "done", &["round-2/submit.md"]);
        scan_session(&watches, &main, data, "feature");

        assert_eq!(watches.to_submit().len(), 1);
    }

    /// The `/api/watch` target with the query `query`.
    fn watch_target(query: &str) -> String {
        format!("/api/watch{query}")
    }

    /// The JSON of the `/api/watch` reply for PR 42 in `/m-fix`.
    fn watch_reply(watches: &Watches) -> Value {
        let query = format!("{}&number=42", path_query("/m-fix"));
        let response = get_watch(watches, &watch_target(&query));

        assert_eq!(response.status, 200);

        serde_json::from_slice(&response.body).unwrap()
    }

    #[test]
    fn the_watch_route_gives_the_head_of_a_dismissed_watch() {
        let watches = watching(watch(Some("bbb"), Some("bbb")));

        assert_eq!(
            watch_reply(&watches),
            json!({ "head": "bbb", "ended": false })
        );
    }

    #[test]
    fn the_watch_route_reports_an_ended_watch() {
        let ended = Watch {
            ended: true,
            ..watch(Some("bbb"), None)
        };
        let watches = watching(ended);

        assert_eq!(
            watch_reply(&watches),
            json!({ "head": "bbb", "ended": true })
        );

        watches.update(|list| list.push(watch(Some("ccc"), None)));

        assert_eq!(
            watch_reply(&watches),
            json!({ "head": "ccc", "ended": false }),
            "a live watch comes before an ended one"
        );
    }

    #[test]
    fn the_watch_route_gives_a_null_head_before_the_first_poll() {
        let watches = watching(watch(None, None));

        assert_eq!(
            watch_reply(&watches),
            json!({ "head": null, "ended": false })
        );
    }

    #[test]
    fn the_watch_route_needs_a_known_worktree_and_pr() {
        let watches = watching(watch(Some("bbb"), None));
        let path = path_query("/m-fix");

        for query in [
            format!("{}&number=42", path_query("/other")),
            format!("{path}&number=43"),
            "?number=42".to_string(),
            path.clone(),
            format!("{path}&number=x"),
        ] {
            let response = get_watch(&watches, &watch_target(&query));

            assert_eq!(response.status, 404, "{query}");
        }
    }
}
