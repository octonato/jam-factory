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

//! Lists the Rex session labels and opens the Rex session of a worktree in the Rex app, with the local `rex` CLI.

use std::collections::HashSet;
use std::fmt;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::runner::Runner;

/// The block flavor of a terminal.
const SHELL: &str = "com.superlogical.terminal.shell";

/// The connection state of a client that went away.
const LOST: &str = "lost";

/// The platform of a Rex app on a Mac.
const MACOS: &str = "macos";

/// The `rex` flag that stops it from starting a missing local server.
const NO_AUTOSTART: &str = "--autostart=false";

/// A Rex ID, given as a string or a number.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(untagged)]
enum Id {
    Text(String),
    Number(u64),
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Id::Text(text) => f.write_str(text),
            Id::Number(number) => write!(f, "{number}"),
        }
    }
}

/// The reply of `session.list`.
#[derive(Deserialize)]
struct Sessions {
    sessions: Vec<Session>,
}

/// A session of the Rex server.
#[derive(Deserialize)]
struct Session {
    session_id: Id,
    label: Option<String>,
}

/// The reply of `session.create`.
#[derive(Deserialize)]
struct Created {
    session_id: Id,
}

/// The reply of `client.list`.
#[derive(Deserialize)]
struct Clients {
    clients: Vec<Client>,
}

/// A client connected to the Rex server.
#[derive(Deserialize)]
struct Client {
    client_id: Id,
    connection_state: Option<String>,
    info: Option<ClientInfo>,
}

/// What a client tells the Rex server about itself.
#[derive(Deserialize)]
struct ClientInfo {
    platform: Option<String>,
}

impl Client {
    fn is_connected(&self) -> bool {
        self.connection_state.as_deref() != Some(LOST)
    }

    fn is_macos(&self) -> bool {
        self.info
            .as_ref()
            .is_some_and(|info| info.platform.as_deref() == Some(MACOS))
    }
}

/// The Rex session label `{author}@{org}/{repo}/{branch}`, with the last `/` segment of `branch`.
pub fn label(author: &str, org: &str, repo: &str, branch: &str) -> String {
    format!("{author}@{org}/{repo}/{}", last_segment(branch))
}

/// The last `/` segment of `branch`.
pub fn last_segment(branch: &str) -> &str {
    branch.rsplit('/').next().unwrap_or(branch)
}

/// Whether the session label `label` names a worktree of `org/repo`.
pub fn in_repo(label: &str, org: &str, repo: &str) -> bool {
    label
        .split_once('@')
        .and_then(|(_, rest)| rest.strip_prefix(org)?.strip_prefix('/'))
        .and_then(|rest| rest.strip_prefix(repo)?.strip_prefix('/'))
        .is_some()
}

/// The labels of the Rex sessions. Sessions without a label are skipped. A missing Rex server is not started.
pub fn session_labels(runner: &dyn Runner) -> Result<HashSet<String>, String> {
    let reply: Sessions = call_with(runner, "session.list", json!({}), &[NO_AUTOSTART])?;

    let labels = reply
        .sessions
        .into_iter()
        .filter_map(|session| session.label)
        .collect();

    Ok(labels)
}

/// Switches the Rex app to the session `label`. Creates the session first, with one shell in `worktree` and the window `window`, when none exists.
pub fn open_session(
    runner: &dyn Runner,
    label: &str,
    window: &str,
    worktree: &str,
) -> Result<(), String> {
    let session = find_or_create_session(runner, label, window, worktree)?;

    select_session(runner, label, &session)
}

/// Runs `command` in a new tab of the session `label`, in a terminal in `worktree` labelled `tab`, then switches the Rex app to the session.
/// Creates the session first, with one shell in `worktree` and the window `window`, when none exists.
pub fn run_in_session(
    runner: &dyn Runner,
    label: &str,
    window: &str,
    worktree: &str,
    tab: &str,
    command: &[&str],
) -> Result<(), String> {
    let session = find_or_create_session(runner, label, window, worktree)?;
    let session_arg = session.to_string();

    let args: Vec<String> = [
        "run",
        "-s",
        &session_arg,
        "-c",
        worktree,
        "--label",
        tab,
        "--",
    ]
    .iter()
    .chain(command)
    .map(|arg| arg.to_string())
    .collect();

    runner
        .run("rex", &args)
        .map_err(|error| format!("rex run failed: {error}"))?;

    select_session(runner, label, &session)
}

/// The ID of the session `label`. Creates it first, with one shell in `worktree` and the window `window`, when none exists.
fn find_or_create_session(
    runner: &dyn Runner,
    label: &str,
    window: &str,
    worktree: &str,
) -> Result<Id, String> {
    match find_session(runner, label)? {
        Some(session) => Ok(session),
        None => create_session(runner, label, window, worktree),
    }
}

/// Switches a connected Rex app to the session `session`, labelled `label`.
fn select_session(runner: &dyn Runner, label: &str, session: &Id) -> Result<(), String> {
    let client = app_client(runner)?
        .ok_or_else(|| format!("Rex session {label} exists, but no Rex app is connected"))?;

    let args = [
        "-C".to_string(),
        client.to_string(),
        "do".to_string(),
        "session.select".to_string(),
        format!("session_id={session}"),
    ];

    runner
        .run("rex", &args)
        .map(|_| ())
        .map_err(|error| format!("rex do session.select failed: {error}"))
}

/// The ID of the first session labelled `label`.
fn find_session(runner: &dyn Runner, label: &str) -> Result<Option<Id>, String> {
    let reply: Sessions = call(runner, "session.list", json!({}))?;

    let session = reply
        .sessions
        .into_iter()
        .find(|session| session.label.as_deref() == Some(label));

    Ok(session.map(|session| session.session_id))
}

/// Creates the session `label` with the window `window`, which holds one shell in `worktree`, and gives its ID.
fn create_session(
    runner: &dyn Runner,
    label: &str,
    window: &str,
    worktree: &str,
) -> Result<Id, String> {
    let args = json!({
        "label": label,
        "initial_windows": [{
            "window_label": window,
            "layout": {
                "block": {
                    "flavor": SHELL,
                    "label": window,
                    "options": { "cwd": worktree }
                }
            }
        }]
    });

    let reply: Created = call(runner, "session.create", args)?;

    Ok(reply.session_id)
}

/// The ID of a connected Rex app, one on macOS first.
fn app_client(runner: &dyn Runner) -> Result<Option<Id>, String> {
    let reply: Clients = call(runner, "client.list", json!({ "kinds": ["app"] }))?;

    let connected = || reply.clients.iter().filter(|client| client.is_connected());

    let client = connected()
        .find(|client| client.is_macos())
        .or_else(|| connected().next());

    Ok(client.map(|client| client.client_id.clone()))
}

/// The JSON reply of the Rex API `method`, called with `args`.
fn call<T: DeserializeOwned>(runner: &dyn Runner, method: &str, args: Value) -> Result<T, String> {
    call_with(runner, method, args, &[])
}

/// The JSON reply of the Rex API `method`, called with `args` and the `rex` flags `flags`.
fn call_with<T: DeserializeOwned>(
    runner: &dyn Runner,
    method: &str,
    args: Value,
    flags: &[&str],
) -> Result<T, String> {
    let mut command = vec!["api".to_string(), "call".to_string(), method.to_string()];
    command.extend(flags.iter().map(|flag| flag.to_string()));
    command.push(args.to_string());

    let reply = runner
        .run("rex", &command)
        .map_err(|error| format!("rex api call {method} failed: {error}"))?;

    serde_json::from_str(&reply)
        .map_err(|error| format!("Bad reply to rex api call {method}: {error}"))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    const LABEL: &str = "me@o/r/feat";

    /// A runner that records its calls. It returns the stdout of the first reply whose key matches an arg.
    struct StubRunner {
        replies: Vec<(&'static str, String)>,
        calls: Mutex<Vec<Vec<String>>>,
    }

    impl StubRunner {
        fn new(replies: &[(&'static str, &str)]) -> StubRunner {
            StubRunner {
                replies: replies
                    .iter()
                    .map(|(key, reply)| (*key, reply.to_string()))
                    .collect(),
                calls: Mutex::new(Vec::new()),
            }
        }

        /// Each call so far, as the program followed by its args.
        fn calls(&self) -> Vec<Vec<String>> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl Runner for StubRunner {
        fn run(&self, program: &str, args: &[String]) -> Result<String, String> {
            let mut call = vec![program.to_string()];
            call.extend_from_slice(args);
            self.calls.lock().unwrap().push(call);

            let reply = self
                .replies
                .iter()
                .find(|(key, _)| args.iter().any(|arg| arg == key))
                .map(|(_, reply)| reply.clone());

            Ok(reply.unwrap_or_default())
        }
    }

    fn words(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    fn list_sessions() -> Vec<String> {
        words(&["rex", "api", "call", "session.list", "{}"])
    }

    fn list_clients() -> Vec<String> {
        words(&["rex", "api", "call", "client.list", r#"{"kinds":["app"]}"#])
    }

    fn select(client: &str, session: &str) -> Vec<String> {
        words(&[
            "rex",
            "-C",
            client,
            "do",
            "session.select",
            &format!("session_id={session}"),
        ])
    }

    /// A `client.list` reply with `clients`, each as `(id, connection state, platform)`.
    fn clients(clients: &[(&str, &str, &str)]) -> String {
        let clients: Vec<Value> = clients
            .iter()
            .map(|(id, state, platform)| {
                json!({ "client_id": id, "connection_state": state, "info": { "platform": platform } })
            })
            .collect();

        json!({ "clients": clients }).to_string()
    }

    /// The client the Rex app gets switched with, after `client.list` gives `reply`.
    fn chosen_client(reply: &str) -> Option<String> {
        let sessions = r#"{"sessions":[{"session_id":"s1","label":"me@o/r/feat"}]}"#;
        let runner = StubRunner::new(&[("session.list", sessions), ("client.list", reply)]);

        open_session(&runner, LABEL, "feat", "/w/feat").ok()?;

        runner.calls().last().map(|call| call[2].clone())
    }

    #[test]
    fn the_label_uses_the_last_branch_segment() {
        assert_eq!(label("me", "o", "r", "me/feat"), "me@o/r/feat");
        assert_eq!(label("me", "o", "r", "a/b/feat"), "me@o/r/feat");
        assert_eq!(label("me", "o", "r", "feat"), "me@o/r/feat");
        assert_eq!(label("me", "o", "r", "1234567"), "me@o/r/1234567");
    }

    #[test]
    fn in_repo_matches_the_org_and_the_repo() {
        assert!(in_repo("me@o/r/feat", "o", "r"));
        assert!(in_repo("alice@o/r/x", "o", "r"));
        assert!(!in_repo("me@o/rx/feat", "o", "r"));
        assert!(!in_repo("me@ox/r/feat", "o", "r"));
        assert!(!in_repo("me@o/r", "o", "r"));
        assert!(!in_repo("o/r/feat", "o", "r"));
    }

    #[test]
    fn an_existing_session_is_selected_without_creating_one() {
        let sessions = r#"{"sessions":[
            {"session_id":"s1","label":"me@o/r/other"},
            {"session_id":"s2","label":"me@o/r/feat"},
            {"session_id":"s3","label":"me@o/r/feat"},
            {"session_id":"s4"}
        ]}"#;
        let runner = StubRunner::new(&[
            ("session.list", sessions),
            (
                "client.list",
                clients(&[("c1", "connected", "macos")]).as_str(),
            ),
        ]);

        assert_eq!(open_session(&runner, LABEL, "feat", "/w/feat"), Ok(()));

        assert_eq!(
            runner.calls(),
            vec![list_sessions(), list_clients(), select("c1", "s2")]
        );
    }

    #[test]
    fn a_missing_session_is_created_in_the_worktree() {
        let sessions = r#"{"sessions":[{"session_id":"s1","label":"me@o/r/other"}]}"#;
        let runner = StubRunner::new(&[
            ("session.list", sessions),
            ("session.create", r#"{"session_id":9}"#),
            (
                "client.list",
                clients(&[("c1", "connected", "macos")]).as_str(),
            ),
        ]);

        assert_eq!(open_session(&runner, LABEL, "feat", "/w/feat x"), Ok(()));

        let calls = runner.calls();

        assert_eq!(calls.len(), 4, "{calls:?}");
        assert_eq!(calls[0], list_sessions());
        assert_eq!(
            calls[1][..4],
            words(&["rex", "api", "call", "session.create"])
        );
        assert_eq!(
            serde_json::from_str::<Value>(&calls[1][4]).unwrap(),
            json!({
                "label": LABEL,
                "initial_windows": [{
                    "window_label": "feat",
                    "layout": {
                        "block": {
                            "flavor": "com.superlogical.terminal.shell",
                            "label": "feat",
                            "options": { "cwd": "/w/feat x" }
                        }
                    }
                }]
            })
        );
        assert_eq!(calls[2], list_clients());
        assert_eq!(calls[3], select("c1", "9"));
    }

    /// The `rex run` call of `claude /jam:review` in `session`.
    fn run_review(session: &str) -> Vec<String> {
        words(&[
            "rex",
            "run",
            "-s",
            session,
            "-c",
            "/w/feat",
            "--label",
            "review",
            "--",
            "claude",
            "/jam:review",
        ])
    }

    #[test]
    fn run_in_session_adds_a_tab_to_the_existing_session() {
        let sessions = r#"{"sessions":[{"session_id":"s2","label":"me@o/r/feat"}]}"#;
        let runner = StubRunner::new(&[
            ("session.list", sessions),
            (
                "client.list",
                clients(&[("c1", "connected", "macos")]).as_str(),
            ),
        ]);

        let result = run_in_session(
            &runner,
            LABEL,
            "feat",
            "/w/feat",
            "review",
            &["claude", "/jam:review"],
        );

        assert_eq!(result, Ok(()));
        assert_eq!(
            runner.calls(),
            vec![
                list_sessions(),
                run_review("s2"),
                list_clients(),
                select("c1", "s2")
            ]
        );
    }

    #[test]
    fn run_in_session_creates_a_missing_session_first() {
        let runner = StubRunner::new(&[
            ("session.list", r#"{"sessions":[]}"#),
            ("session.create", r#"{"session_id":9}"#),
            (
                "client.list",
                clients(&[("c1", "connected", "macos")]).as_str(),
            ),
        ]);

        let result = run_in_session(
            &runner,
            LABEL,
            "feat",
            "/w/feat",
            "review",
            &["claude", "/jam:review"],
        );

        let calls = runner.calls();

        assert_eq!(result, Ok(()));
        assert_eq!(calls.len(), 5, "{calls:?}");
        assert_eq!(
            calls[1][..4],
            words(&["rex", "api", "call", "session.create"])
        );
        assert_eq!(calls[2], run_review("9"));
        assert_eq!(calls[4], select("c1", "9"));
    }

    #[test]
    fn a_lost_client_is_skipped_and_macos_is_preferred() {
        let mac_and_linux = clients(&[
            ("c1", "lost", "macos"),
            ("c2", "connected", "linux"),
            ("c3", "connected", "macos"),
        ]);
        let linux_only = clients(&[("c1", "lost", "macos"), ("c2", "connected", "linux")]);

        assert_eq!(chosen_client(&mac_and_linux).as_deref(), Some("c3"));
        assert_eq!(chosen_client(&linux_only).as_deref(), Some("c2"));
    }

    #[test]
    fn no_app_client_is_an_error() {
        let sessions = r#"{"sessions":[{"session_id":"s1","label":"me@o/r/feat"}]}"#;

        for reply in [clients(&[]), clients(&[("c1", "lost", "macos")])] {
            let runner =
                StubRunner::new(&[("session.list", sessions), ("client.list", reply.as_str())]);

            assert_eq!(
                open_session(&runner, LABEL, "feat", "/w/feat"),
                Err("Rex session me@o/r/feat exists, but no Rex app is connected".to_string())
            );
            assert_eq!(runner.calls(), vec![list_sessions(), list_clients()]);
        }
    }

    #[test]
    fn session_labels_lists_the_labels() {
        let sessions = r#"{"sessions":[{"session_id":"s1","label":"me@o/r/a"},{"session_id":2}]}"#;
        let runner = StubRunner::new(&[("session.list", sessions)]);

        assert_eq!(
            session_labels(&runner),
            Ok(HashSet::from(["me@o/r/a".to_string()]))
        );
        assert_eq!(
            runner.calls(),
            vec![words(&[
                "rex",
                "api",
                "call",
                "session.list",
                "--autostart=false",
                "{}"
            ])]
        );
    }

    #[test]
    fn open_session_keeps_the_autostart() {
        let sessions = r#"{"sessions":[]}"#;
        let runner = StubRunner::new(&[
            ("session.list", sessions),
            ("session.create", r#"{"session_id":9}"#),
            (
                "client.list",
                clients(&[("c1", "connected", "macos")]).as_str(),
            ),
        ]);

        assert_eq!(open_session(&runner, LABEL, "feat", "/w/feat"), Ok(()));

        let calls = runner.calls();

        assert_eq!(calls.len(), 4, "{calls:?}");
        assert!(
            calls
                .iter()
                .all(|call| !call.iter().any(|arg| arg.starts_with("--autostart"))),
            "{calls:?}"
        );
    }

    #[test]
    fn session_labels_fail_on_a_bad_reply() {
        let runner = StubRunner::new(&[("session.list", "not json")]);

        let result = session_labels(&runner);

        assert!(
            result
                .as_ref()
                .is_err_and(|error| error.starts_with("Bad reply to rex api call session.list: ")),
            "{result:?}"
        );
    }

    #[test]
    fn a_bad_reply_is_an_error() {
        let runner = StubRunner::new(&[("session.list", "not json")]);

        let result = open_session(&runner, LABEL, "feat", "/w/feat");

        assert!(
            result
                .as_ref()
                .is_err_and(|error| error.starts_with("Bad reply to rex api call session.list: ")),
            "{result:?}"
        );
    }
}
