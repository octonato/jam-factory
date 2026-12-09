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

//! Posts the PR comment of a review round with `gh`, and records the post in `round-N/submitted.md`.
//! Route: `POST /api/submit/<org>/<repo>/<branch>/<id>?round=<N>`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use jam_factory_store::sessions::SESSION_FILE;
use jam_factory_store::{SessionRef, StoreError};
use serde_json::{Value, json};

use super::api::{
    error_response, json_response, query_field, same_origin, segments, session_ref, worktree,
};
use super::http::{Request, Response};
use super::prs::{Runner, SystemRunner};
use super::repos::RepoList;
use super::watch::{self, Comments, Submission, Watches};
use crate::store::Store;

const TEXT: &str = "text/plain; charset=utf-8";

/// The first line of every posted review body.
const ROBOT_LINE: &str = "🤖 says...";

/// The first line of a `submit.md` that dropped the findings already on the PR.
const DUPLICATES_MARKER: &str = "(duplicates removed)";

const SUBMIT_FILE: &str = "submit.md";
const SUBMITTED_FILE: &str = "submitted.md";

/// The rounds that `gh` posted, by session and round number.
pub type Posted = HashSet<(SessionRef, u64)>;

/// The lock that one post holds from its first read to its record, over the rounds posted since the server started.
static SUBMIT_LOCK: LazyLock<Mutex<Posted>> = LazyLock::new(Mutex::default);

/// A round that can be posted: the session's PR and worktree, and the review body.
struct Postable {
    pr: u64,
    worktree: PathBuf,
    body: String,
}

/// Answers `POST /api/submit/...` with `store`.
pub fn post(
    store: &dyn Store,
    repos: &dyn RepoList,
    watches: &Watches,
    request: &Request,
) -> Response {
    post_inner(
        store,
        request,
        &SystemRunner { bin: None },
        &SUBMIT_LOCK,
        Some((repos, watches)),
    )
}

/// Answers `POST /api/submit/...` with `store`, running `gh` with `runner` and holding `lock` over the rounds posted.
pub fn post_with(
    store: &dyn Store,
    request: &Request,
    runner: &dyn Runner,
    lock: &Mutex<Posted>,
) -> Response {
    post_inner(store, request, runner, lock, None)
}

fn post_inner(
    store: &dyn Store,
    request: &Request,
    runner: &dyn Runner,
    lock: &Mutex<Posted>,
    watching: Option<(&dyn RepoList, &Watches)>,
) -> Response {
    if !same_origin(request) {
        return Response::error(403);
    }

    let segments = segments(&request.target);

    let ["", "api", "submit", org, repo, branch, id] = segments.as_slice() else {
        return Response::error(404);
    };

    let Some(round) = query_round(&request.target) else {
        return Response::error(404);
    };

    let session = match session_ref([org, repo, branch, id]) {
        Ok(session) => session,
        Err(error) => return error_response(&error),
    };

    let mut posted = lock.lock().unwrap_or_else(PoisonError::into_inner);

    let postable = match postable(store, &session, round, &posted) {
        Ok(postable) => postable,
        Err(response) => return response,
    };

    let previous = watching.and_then(|(_, watches)| {
        watches.list().into_iter().find(|watch| {
            watch.number == postable.pr && Path::new(&watch.worktree) == postable.worktree
        })
    });
    let previous_head = previous.as_ref().and_then(|watch| watch.head.clone());
    let comments = watch::comment_baseline(&postable.worktree, postable.pr, runner)
        .unwrap_or_else(|_| previous.and_then(|watch| watch.comments));
    let endpoint = format!("repos/{{owner}}/{{repo}}/pulls/{}/reviews", postable.pr);
    let body = format!("body={}", postable.body);
    let args = [
        "api",
        "--method",
        "POST",
        &endpoint,
        "-f",
        "event=COMMENT",
        "-f",
        &body,
    ];

    match runner.run(&postable.worktree, "gh", &args) {
        Ok(reply) => {
            posted.insert((session.clone(), round));
            let response = record(store, &session, round, &postable, &reply, comments.as_ref());
            if response.status == 200
                && let Some((repos, watches)) = watching
            {
                watches.scan(store, repos, runner);
                watches.just_submitted(
                    &postable.worktree.display().to_string(),
                    postable.pr,
                    previous_head.as_deref(),
                );
            }
            response
        }
        Err(error) => text_response(500, &error),
    }
}

/// The review body for the `submit.md` text `submit`, or none when it holds no findings.
pub fn review_body(submit: &str) -> Option<String> {
    let text = without_marker(submit).trim();

    (!text.is_empty()).then(|| format!("{ROBOT_LINE}\n\n{text}"))
}

/// `submit` without its first line when that line is exactly the duplicates marker.
fn without_marker(submit: &str) -> &str {
    let (first, rest) = submit.split_once('\n').unwrap_or((submit, ""));

    if first == DUPLICATES_MARKER {
        rest
    } else {
        submit
    }
}

/// The round `round` of the session `s` when it can be posted and is not in `posted`, else the reply that says why not.
fn postable(
    store: &dyn Store,
    s: &SessionRef,
    round: u64,
    posted: &Posted,
) -> Result<Postable, Response> {
    let text = store
        .read_file(s, SESSION_FILE)
        .map_err(|error| error_response(&error))?
        .content;

    let data: Value = serde_json::from_str(&text)
        .map_err(|error| conflict(&format!("{SESSION_FILE} is not JSON: {error}")))?;

    if data.get("flow").and_then(Value::as_str) != Some("review") {
        return Err(conflict("Only a review session can be posted"));
    }

    let stage = data.get("stage").and_then(Value::as_str);
    if stage != Some("done") {
        let stage = stage.unwrap_or("none");
        return Err(conflict(&format!(
            "The session is at stage {stage}, not done"
        )));
    }

    match data.get("round").and_then(Value::as_u64) {
        Some(latest) if latest == round => {}
        Some(latest) => {
            return Err(conflict(&format!(
                "Round {round} is not the latest round {latest}"
            )));
        }
        None => return Err(conflict("The session has no round")),
    }

    let Some(pr) = data.get("pr").and_then(Value::as_u64).filter(|pr| *pr > 0) else {
        return Err(conflict("The session has no PR"));
    };

    let submit = match store.read_file(s, &round_file(round, SUBMIT_FILE)) {
        Ok(file) => file.content,
        Err(StoreError::NotFound(_)) => {
            return Err(conflict(&format!("Round {round} has no {SUBMIT_FILE}")));
        }
        Err(error) => return Err(error_response(&error)),
    };

    let recorded = match store.read_file(s, &round_file(round, SUBMITTED_FILE)) {
        Ok(_) => true,
        Err(StoreError::NotFound(_)) => false,
        Err(error) => return Err(error_response(&error)),
    };

    if recorded || posted.contains(&(s.clone(), round)) {
        return Err(conflict(&format!("Round {round} was already posted")));
    }

    let Some(body) = review_body(&submit) else {
        return Err(conflict(&format!(
            "Round {round}'s {SUBMIT_FILE} has no findings to post"
        )));
    };

    let Some(worktree) = worktree(&text) else {
        return Err(conflict("The session's worktree folder does not exist"));
    };

    Ok(Postable { pr, worktree, body })
}

/// Creates `round-N/submitted.md` for the review in gh's JSON `reply`, and replies with its URL and time.
fn record(
    store: &dyn Store,
    s: &SessionRef,
    round: u64,
    postable: &Postable,
    reply: &str,
    comments: Option<&Comments>,
) -> Response {
    let reply: Value = match serde_json::from_str(reply) {
        Ok(reply) => reply,
        Err(error) => return not_recorded(None, &format!("gh's reply is not JSON: {error}")),
    };

    let id = reply.get("id").and_then(Value::as_u64);
    let url = reply.get("html_url").and_then(Value::as_str);
    let posted = reply.get("submitted_at").and_then(Value::as_str);

    let (Some(id), Some(url), Some(posted)) = (id, url, posted) else {
        let missing = [
            ("id", id.is_none()),
            ("html_url", url.is_none()),
            ("submitted_at", posted.is_none()),
        ]
        .into_iter()
        .filter_map(|(name, missing)| missing.then_some(name))
        .collect::<Vec<_>>()
        .join(", ");

        return not_recorded(url, &format!("gh's reply has no {missing}"));
    };

    let head = reply
        .get("commit_id")
        .and_then(Value::as_str)
        .filter(|head| !head.is_empty());
    let comment_ids = comments
        .filter(|comments| Some(&comments.at) == watch::timestamp(posted).as_ref())
        .and_then(|comments| comments.ids.clone())
        .unwrap_or_default();
    let submission = Submission {
        review: id,
        posted: posted.to_string(),
        head: head.map(str::to_string),
        comment_ids: Some(comment_ids),
    };
    let content = submitted_record(round, postable.pr, &submission, url, &postable.body);

    match store.create_file(s, &round_file(round, SUBMITTED_FILE), &content) {
        Ok(_) => json_response(&json!({ "url": url, "posted": posted })),
        Err(error) => not_recorded(Some(url), &error.to_string()),
    }
}

/// The content of `round-N/submitted.md`.
fn submitted_record(round: u64, pr: u64, submission: &Submission, url: &str, body: &str) -> String {
    let review = submission.review;
    let posted = &submission.posted;
    let head = submission
        .head
        .as_ref()
        .map(|head| format!("- head: {head}\n"))
        .unwrap_or_default();
    let comments = submission
        .comment_ids
        .as_ref()
        .map(|ids| format!("- comment-ids: {}\n", json!(ids)))
        .unwrap_or_default();
    format!(
        "# Submitted: round {round}\n\n\
         - pr: {pr}\n\
         - review: {review}\n\
         - url: {url}\n\
         - posted: {posted}\n\
         {head}\
         {comments}\n\
         ## Body\n\n\
         {body}"
    )
}

/// The positive number in the `round` field of the query in `target`.
fn query_round(target: &str) -> Option<u64> {
    query_field(target, "round")
        .and_then(|round| round.parse().ok())
        .filter(|round| *round > 0)
}

/// The path of the file `name` in the folder of round `round`.
fn round_file(round: u64, name: &str) -> String {
    format!("round-{round}/{name}")
}

/// The 500 reply for a posted review whose record was not created, naming its `url` when known.
fn not_recorded(url: Option<&str>, error: &str) -> Response {
    let text = match url {
        Some(url) => format!("Posted {url}, but could not write {SUBMITTED_FILE}: {error}"),
        None => format!("Posted, but could not write {SUBMITTED_FILE}: {error}"),
    };

    text_response(500, &text)
}

/// The 409 reply with the reason `reason`.
fn conflict(reason: &str) -> Response {
    text_response(409, reason)
}

/// A plain-text reply with `status` and the body `text`.
fn text_response(status: u16, text: &str) -> Response {
    Response::new(status, TEXT, text.as_bytes().to_vec())
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::fs;
    use std::path::Path;
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::thread;
    use std::time::Duration;

    use super::*;
    use crate::server::fake_store::FakeStore;

    const TIMEOUT: Duration = Duration::from_secs(5);

    /// The time a second post gets to reach `gh` while the first one runs it.
    const OVERLAP: Duration = Duration::from_millis(200);

    const TARGET: &str = "/api/submit/o/stack/main/a?round=2";

    const SUBMIT: &str = "**[must-fix]**\nA title\n";

    const SUBMIT_PATH: &str = "round-2/submit.md";

    const SUBMITTED_PATH: &str = "round-2/submitted.md";

    const URL: &str = "https://github.com/o/r/pull/42#pullrequestreview-7";

    /// The `gh api` reply for the review `7` on the PR `42` of `o/r`.
    const REPLY: &str = r#"{"id":7,"html_url":"https://github.com/o/r/pull/42#pullrequestreview-7","submitted_at":"2026-12-05T18:02:11Z"}"#;

    /// A runner call: the folder, the program and its arguments.
    type Call = (PathBuf, String, Vec<String>);

    /// An unpostable round: the fixture change, the target and the text that names the cause.
    type Unpostable = (fn(&Fixture), &'static str, &'static str);

    /// A runner that records each call and replies from a queue.
    struct StubRunner {
        calls: Mutex<Vec<Call>>,
        replies: Mutex<VecDeque<Result<String, String>>>,
    }

    impl StubRunner {
        fn posting(replies: Vec<Result<String, String>>) -> StubRunner {
            let mut polled = vec![Ok("[[]]".to_string()); 3];
            polled.extend(replies);
            Self::new(polled)
        }

        fn new(replies: Vec<Result<String, String>>) -> StubRunner {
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

    /// A store holding the done review session `o/stack/main/a` at round 2 with its `submit.md`, that session's worktree, and the rounds posted.
    struct Fixture {
        store: FakeStore,
        worktree: PathBuf,
        posted: Mutex<Posted>,
        _dir: tempfile::TempDir,
    }

    impl Fixture {
        /// The content of the session's `session.json`.
        fn session(&self) -> Value {
            serde_json::from_str(&self.store.file("session.json").unwrap()).unwrap()
        }

        /// Sets `field` to `value` in the session's `session.json`.
        fn set(&self, field: &str, value: Value) {
            let mut session = self.session();
            session[field] = value;

            self.store.write("session.json", &session.to_string());
        }

        /// Removes `field` from the session's `session.json`.
        fn unset(&self, field: &str) {
            let mut session = self.session();
            session.as_object_mut().unwrap().remove(field);

            self.store.write("session.json", &session.to_string());
        }
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let worktree = dir.path().join("worktree");
        fs::create_dir(&worktree).unwrap();

        let session = json!({
            "flow": "review",
            "stage": "done",
            "round": 2,
            "pr": 42,
            "worktree": worktree,
        });

        let store = FakeStore::default();
        store.write("session.json", &session.to_string());
        store.write(SUBMIT_PATH, SUBMIT);

        Fixture {
            store,
            worktree,
            posted: Mutex::default(),
            _dir: dir,
        }
    }

    fn request(target: &str, headers: &[(&str, &str)]) -> Request {
        let mut all = vec![("Host".to_string(), "127.0.0.1:1".to_string())];
        for (name, value) in headers {
            all.push((name.to_string(), value.to_string()));
        }

        Request {
            method: "POST".to_string(),
            target: target.to_string(),
            headers: all,
            body: Vec::new(),
        }
    }

    /// Posts `target` to the fixture's store, running `gh` with `runner`.
    fn post_to(f: &Fixture, target: &str, runner: &dyn Runner) -> Response {
        post_with(&f.store, &request(target, &[]), runner, &f.posted)
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    fn body(response: &Response) -> Value {
        serde_json::from_slice(&response.body).unwrap()
    }

    fn text(response: &Response) -> String {
        String::from_utf8(response.body.clone()).unwrap()
    }

    #[test]
    fn the_body_starts_with_the_robot_line() {
        assert_eq!(
            review_body("**[nit]**\nX\n").unwrap(),
            "🤖 says...\n\n**[nit]**\nX"
        );
    }

    #[test]
    fn the_duplicates_marker_is_dropped_only_on_the_first_line() {
        assert_eq!(
            review_body("(duplicates removed)\n\nA\n").unwrap(),
            "🤖 says...\n\nA"
        );
        assert_eq!(
            review_body("(duplicates removed)\nA").unwrap(),
            "🤖 says...\n\nA"
        );
        assert_eq!(
            review_body("A\n\n(duplicates removed)\n").unwrap(),
            "🤖 says...\n\nA\n\n(duplicates removed)"
        );
    }

    #[test]
    fn a_submit_without_findings_gives_no_body() {
        assert_eq!(review_body(""), None);
        assert_eq!(review_body("  \n\n"), None);
        assert_eq!(review_body("(duplicates removed)\n\n"), None);
        assert_eq!(review_body("(duplicates removed)"), None);
    }

    #[test]
    fn posting_runs_gh_api_in_the_worktree_and_records_the_review() {
        let f = fixture();
        let runner = StubRunner::posting(vec![Ok(REPLY.to_string())]);

        let response = post_to(&f, TARGET, &runner);

        assert_eq!(response.status, 200, "{}", text(&response));
        assert_eq!(
            body(&response),
            json!({ "url": URL, "posted": "2026-12-05T18:02:11Z" })
        );

        let args = strings(&[
            "api",
            "--method",
            "POST",
            "repos/{owner}/{repo}/pulls/42/reviews",
            "-f",
            "event=COMMENT",
            "-f",
            "body=🤖 says...\n\n**[must-fix]**\nA title",
        ]);
        assert_eq!(
            runner.calls(),
            [
                (
                    f.worktree.clone(),
                    "gh".to_string(),
                    strings(&[
                        "api",
                        "--paginate",
                        "--slurp",
                        "repos/{owner}/{repo}/issues/42/comments?per_page=100"
                    ])
                ),
                (
                    f.worktree.clone(),
                    "gh".to_string(),
                    strings(&[
                        "api",
                        "--paginate",
                        "--slurp",
                        "repos/{owner}/{repo}/pulls/42/comments?per_page=100"
                    ])
                ),
                (
                    f.worktree.clone(),
                    "gh".to_string(),
                    strings(&[
                        "api",
                        "--paginate",
                        "--slurp",
                        "repos/{owner}/{repo}/pulls/42/reviews?per_page=100"
                    ])
                ),
                (f.worktree.clone(), "gh".to_string(), args),
            ]
        );

        let record = "# Submitted: round 2\n\
                      \n\
                      - pr: 42\n\
                      - review: 7\n\
                      - url: https://github.com/o/r/pull/42#pullrequestreview-7\n\
                      - posted: 2026-12-05T18:02:11Z\n\
                      - comment-ids: []\n\
                      \n\
                      ## Body\n\
                      \n\
                      🤖 says...\n\
                      \n\
                      **[must-fix]**\n\
                      A title";
        assert_eq!(f.store.file(SUBMITTED_PATH).as_deref(), Some(record));
    }

    #[test]
    fn a_successful_submission_records_the_reviewed_head_and_acknowledges_immediately() {
        let f = fixture();
        let watches = Watches::load(Some(f._dir.path().join("watches.json")));
        let worktree = f.worktree.display().to_string();
        watches.update(|list| {
            list.push(crate::server::watch::Watch {
                repo: "/main".to_string(),
                number: 42,
                worktree: worktree.clone(),
                branch: None,
                head: Some("stale".to_string()),
                dismissed: None,
                ended: false,
                own: false,
                submitted: None,
                acknowledged_head: None,
                comments: None,
                acknowledged_comments: None,
            })
        });
        watches.set_local_head(&worktree, "old");
        assert_eq!(watches.notifications().len(), 1);
        let mut reply: Value = serde_json::from_str(REPLY).unwrap();
        reply["commit_id"] = json!("reviewed");
        let runner = StubRunner::new(vec![
            Ok(json!([[{"id":6,"created_at":"2026-12-05T18:02:11Z"}]]).to_string()),
            Ok(json!([[{"id":5,"created_at":"2026-12-05T18:02:11Z"}]]).to_string()),
            Ok(
                json!([[{"id":4,"submitted_at":"2026-12-05T18:02:11Z","body":"Earlier review"}]])
                    .to_string(),
            ),
            Ok(reply.to_string()),
            Ok("reviewed".to_string()),
            Ok("main".to_string()),
        ]);
        let response = post_inner(
            &f.store,
            &request(TARGET, &[]),
            &runner,
            &f.posted,
            Some((&crate::server::repos::FixedRepos(Vec::new()), &watches)),
        );

        assert_eq!(response.status, 200, "{}", text(&response));
        assert!(
            f.store
                .file(SUBMITTED_PATH)
                .unwrap()
                .contains("- head: reviewed\n")
        );
        assert_eq!(
            watches.list()[0].acknowledged_head.as_deref(),
            Some("reviewed")
        );
        assert_eq!(watches.list()[0].head.as_deref(), Some("reviewed"));
        let ids = vec![
            "discussion:6".to_string(),
            "inline:5".to_string(),
            "review:4".to_string(),
        ];
        assert_eq!(
            watches.list()[0].submitted.as_ref().unwrap().comment_ids,
            Some(ids.clone())
        );
        assert!(
            f.store
                .file(SUBMITTED_PATH)
                .unwrap()
                .contains(&format!("- comment-ids: {}\n", json!(ids)))
        );
        let mut acknowledged = ids;
        acknowledged.push("review:7".to_string());
        assert_eq!(
            watches.list()[0]
                .acknowledged_comments
                .as_ref()
                .unwrap()
                .ids,
            Some(acknowledged)
        );
        assert!(watches.notifications().is_empty());
        assert_eq!(watches.reviewed().len(), 1);
        let restarted = Watches::load(Some(f._dir.path().join("watches.json")));
        assert_eq!(restarted.reviewed().len(), 1);
    }

    #[test]
    fn a_failed_comment_snapshot_keeps_known_ids_and_discards_partial_activity() {
        let f = fixture();
        let watches = Watches::load(None);
        let worktree = f.worktree.display().to_string();
        watches.update(|list| {
            list.push(crate::server::watch::Watch {
                repo: "/main".to_string(),
                number: 42,
                worktree: worktree.clone(),
                branch: None,
                head: Some("reviewed".to_string()),
                dismissed: None,
                ended: false,
                own: false,
                submitted: None,
                acknowledged_head: None,
                comments: Some(Comments {
                    at: watch::timestamp("2026-12-05T18:02:11Z").unwrap(),
                    ids: Some(vec!["discussion:6".to_string()]),
                }),
                acknowledged_comments: None,
            })
        });
        let runner = StubRunner::new(vec![
            Ok(json!([[{"id":8,"created_at":"2026-12-05T18:02:11Z"}]]).to_string()),
            Err("offline".to_string()),
            Ok(REPLY.to_string()),
            Ok("reviewed".to_string()),
            Ok("main".to_string()),
        ]);
        let response = post_inner(
            &f.store,
            &request(TARGET, &[]),
            &runner,
            &f.posted,
            Some((&crate::server::repos::FixedRepos(Vec::new()), &watches)),
        );

        assert_eq!(response.status, 200, "{}", text(&response));
        assert_eq!(
            watches.list()[0]
                .acknowledged_comments
                .as_ref()
                .unwrap()
                .ids,
            Some(vec!["discussion:6".to_string(), "review:7".to_string()])
        );
        assert!(
            f.store
                .file(SUBMITTED_PATH)
                .unwrap()
                .contains("- comment-ids: [\"discussion:6\"]\n")
        );
    }

    #[test]
    fn a_failed_submission_does_not_acknowledge_outstanding_activity() {
        let f = fixture();
        let watches = Watches::load(None);
        let worktree = f.worktree.display().to_string();
        watches.update(|list| {
            list.push(crate::server::watch::Watch {
                repo: "/main".to_string(),
                number: 42,
                worktree: worktree.clone(),
                branch: None,
                head: Some("new".to_string()),
                dismissed: None,
                ended: false,
                own: false,
                submitted: None,
                acknowledged_head: None,
                comments: None,
                acknowledged_comments: None,
            })
        });
        watches.set_local_head(&worktree, "old");
        let before = watches.list();
        let runner = StubRunner::posting(vec![Err("offline".to_string())]);
        let response = post_inner(
            &f.store,
            &request(TARGET, &[]),
            &runner,
            &f.posted,
            Some((&crate::server::repos::FixedRepos(Vec::new()), &watches)),
        );

        assert_eq!(response.status, 500);
        assert_eq!(watches.list(), before);
        assert_eq!(watches.notifications().len(), 1);
        assert!(watches.reviewed().is_empty());
    }

    #[test]
    fn each_unpostable_round_is_409_without_gh() {
        let rows: [Unpostable; 8] = [
            (|f| f.set("flow", json!("build")), TARGET, "review session"),
            (|f| f.set("stage", json!("submit")), TARGET, "stage submit"),
            (
                |_| {},
                "/api/submit/o/stack/main/a?round=1",
                "latest round 2",
            ),
            (|f| f.unset("pr"), TARGET, "no PR"),
            (|f| f.store.remove(SUBMIT_PATH), TARGET, "no submit.md"),
            (
                |f| f.store.write(SUBMITTED_PATH, "# Submitted: round 2\n"),
                TARGET,
                "already posted",
            ),
            (
                |f| f.store.write(SUBMIT_PATH, "(duplicates removed)\n\n"),
                TARGET,
                "no findings",
            ),
            (
                |f| f.set("worktree", json!(f.worktree.join("gone"))),
                TARGET,
                "does not exist",
            ),
        ];

        for (setup, target, cause) in rows {
            let f = fixture();
            setup(&f);

            let before = f.store.file(SUBMITTED_PATH);
            let runner = StubRunner::posting(vec![Ok(REPLY.to_string())]);

            let response = post_to(&f, target, &runner);

            assert_eq!(response.status, 409, "{cause}");
            assert!(
                text(&response).contains(cause),
                "{cause}: {}",
                text(&response)
            );
            assert!(runner.calls().is_empty(), "{cause}");
            assert_eq!(f.store.file(SUBMITTED_PATH), before, "{cause}");
        }
    }

    #[test]
    fn a_gh_failure_is_500_and_writes_no_record() {
        let f = fixture();
        let runner = StubRunner::posting(vec![Err("gh: HTTP 422".to_string())]);

        let response = post_to(&f, TARGET, &runner);

        assert_eq!(response.status, 500);
        assert_eq!(text(&response), "gh: HTTP 422");
        assert_eq!(f.store.file(SUBMITTED_PATH), None);
    }

    #[test]
    fn a_reply_without_a_url_is_500_and_writes_no_record() {
        let f = fixture();
        let runner = StubRunner::posting(vec![Ok(r#"{"id":7}"#.to_string())]);

        let response = post_to(&f, TARGET, &runner);

        assert_eq!(response.status, 500);
        assert!(
            text(&response).starts_with("Posted, but could not write submitted.md:"),
            "{}",
            text(&response)
        );
        assert_eq!(f.store.file(SUBMITTED_PATH), None);
    }

    #[test]
    fn a_failed_record_write_is_500_with_the_url() {
        let mut f = fixture();
        let exists = format!("{SUBMITTED_PATH} already exists");
        f.store.create_failure = Some(StoreError::Exists(exists));
        let runner = StubRunner::posting(vec![Ok(REPLY.to_string())]);

        let response = post_to(&f, TARGET, &runner);

        let expected = format!("Posted {URL}, but could not write submitted.md:");

        assert_eq!(response.status, 500);
        assert!(
            text(&response).starts_with(&expected),
            "{}",
            text(&response)
        );
        assert_eq!(f.store.file(SUBMITTED_PATH), None);
    }

    #[test]
    fn a_round_whose_record_failed_is_not_posted_again() {
        let mut f = fixture();
        let exists = format!("{SUBMITTED_PATH} already exists");
        f.store.create_failure = Some(StoreError::Exists(exists));
        let runner = StubRunner::posting(vec![Ok(REPLY.to_string()), Ok(REPLY.to_string())]);

        let first = post_to(&f, TARGET, &runner);

        f.store.create_failure = None;

        let second = post_to(&f, TARGET, &runner);

        assert_eq!(first.status, 500, "{}", text(&first));
        assert_eq!(second.status, 409, "{}", text(&second));
        assert!(
            text(&second).contains("already posted"),
            "{}",
            text(&second)
        );
        assert_eq!(runner.calls().len(), 4);
        assert_eq!(f.store.file(SUBMITTED_PATH), None);
    }

    #[test]
    fn a_post_while_gh_runs_waits_and_is_not_posted_again() {
        let f = fixture();
        let (started, starts) = mpsc::channel();
        let (release, released) = mpsc::channel();
        let runner = GatedRunner {
            stub: StubRunner::posting(vec![Ok(REPLY.to_string()), Ok(REPLY.to_string())]),
            started,
            released: Mutex::new(released),
        };

        let (first, second, overlapped) = thread::scope(|scope| {
            let first = scope.spawn(|| post_to(&f, TARGET, &runner));
            starts
                .recv_timeout(TIMEOUT)
                .expect("the first post runs gh");

            let second = scope.spawn(|| post_to(&f, TARGET, &runner));
            let overlapped = starts.recv_timeout(OVERLAP).is_ok();

            drop(release);

            (first.join().unwrap(), second.join().unwrap(), overlapped)
        });

        assert!(!overlapped, "a second gh started while the first ran");
        assert_eq!(runner.stub.calls().len(), 4);
        assert_eq!(first.status, 200, "{}", text(&first));
        assert_eq!(second.status, 409, "{}", text(&second));
        assert!(
            text(&second).contains("already posted"),
            "{}",
            text(&second)
        );
    }

    #[test]
    fn a_foreign_origin_is_403() {
        let f = fixture();
        let runner = StubRunner::posting(vec![Ok(REPLY.to_string())]);
        let foreign = request(TARGET, &[("Origin", "http://evil.example")]);

        let response = post_with(&f.store, &foreign, &runner, &f.posted);

        assert_eq!(response.status, 403);
        assert!(f.store.reads().is_empty());
        assert!(runner.calls().is_empty());
    }

    #[test]
    fn a_bad_round_or_session_is_404() {
        let f = fixture();
        let runner = StubRunner::posting(vec![Ok(REPLY.to_string())]);

        for target in [
            "/api/submit/o/stack/main/a?round=0",
            "/api/submit/o/stack/main/a?round=x",
            "/api/submit/o/stack/main/a",
            "/api/submit/o/stack/main/zz?round=2",
        ] {
            let response = post_to(&f, target, &runner);

            assert_eq!(response.status, 404, "{target}");
        }

        assert!(runner.calls().is_empty());
    }
}
