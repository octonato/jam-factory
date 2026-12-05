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
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, PoisonError};

use jam_factory_store::sessions::SESSION_FILE;
use jam_factory_store::{SessionRef, StoreError};
use serde_json::{Value, json};

use super::api::{
    error_response, json_response, query_field, same_origin, segments, session_ref, worktree,
};
use super::http::{Request, Response};
use super::prs::{Runner, SystemRunner};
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
pub fn post(store: &dyn Store, request: &Request) -> Response {
    post_with(store, request, &SystemRunner { bin: None }, &SUBMIT_LOCK)
}

/// Answers `POST /api/submit/...` with `store`, running `gh` with `runner` and holding `lock` over the rounds posted.
pub fn post_with(
    store: &dyn Store,
    request: &Request,
    runner: &dyn Runner,
    lock: &Mutex<Posted>,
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
            record(store, &session, round, &postable, &reply)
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

    let content = submitted_record(round, postable.pr, id, url, posted, &postable.body);

    match store.create_file(s, &round_file(round, SUBMITTED_FILE), &content) {
        Ok(_) => json_response(&json!({ "url": url, "posted": posted })),
        Err(error) => not_recorded(Some(url), &error.to_string()),
    }
}

/// The content of `round-N/submitted.md`.
fn submitted_record(
    round: u64,
    pr: u64,
    review: u64,
    url: &str,
    posted: &str,
    body: &str,
) -> String {
    format!(
        "# Submitted: round {round}\n\n\
         - pr: {pr}\n\
         - review: {review}\n\
         - url: {url}\n\
         - posted: {posted}\n\n\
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
        let runner = StubRunner::new(vec![Ok(REPLY.to_string())]);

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
            [(f.worktree.clone(), "gh".to_string(), args)]
        );

        let record = "# Submitted: round 2\n\
                      \n\
                      - pr: 42\n\
                      - review: 7\n\
                      - url: https://github.com/o/r/pull/42#pullrequestreview-7\n\
                      - posted: 2026-12-05T18:02:11Z\n\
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
            let runner = StubRunner::new(vec![Ok(REPLY.to_string())]);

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
        let runner = StubRunner::new(vec![Err("gh: HTTP 422".to_string())]);

        let response = post_to(&f, TARGET, &runner);

        assert_eq!(response.status, 500);
        assert_eq!(text(&response), "gh: HTTP 422");
        assert_eq!(f.store.file(SUBMITTED_PATH), None);
    }

    #[test]
    fn a_reply_without_a_url_is_500_and_writes_no_record() {
        let f = fixture();
        let runner = StubRunner::new(vec![Ok(r#"{"id":7}"#.to_string())]);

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
        let runner = StubRunner::new(vec![Ok(REPLY.to_string())]);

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
        let runner = StubRunner::new(vec![Ok(REPLY.to_string()), Ok(REPLY.to_string())]);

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
        assert_eq!(runner.calls().len(), 1);
        assert_eq!(f.store.file(SUBMITTED_PATH), None);
    }

    #[test]
    fn a_post_while_gh_runs_waits_and_is_not_posted_again() {
        let f = fixture();
        let (started, starts) = mpsc::channel();
        let (release, released) = mpsc::channel();
        let runner = GatedRunner {
            stub: StubRunner::new(vec![Ok(REPLY.to_string()), Ok(REPLY.to_string())]),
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
        assert_eq!(runner.stub.calls().len(), 1);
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
        let runner = StubRunner::new(vec![Ok(REPLY.to_string())]);
        let foreign = request(TARGET, &[("Origin", "http://evil.example")]);

        let response = post_with(&f.store, &foreign, &runner, &f.posted);

        assert_eq!(response.status, 403);
        assert!(f.store.reads().is_empty());
        assert!(runner.calls().is_empty());
    }

    #[test]
    fn a_bad_round_or_session_is_404() {
        let f = fixture();
        let runner = StubRunner::new(vec![Ok(REPLY.to_string())]);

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
