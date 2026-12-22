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

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

use jam_factory_store::root::resolve_repo_entries;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::rex_template::Template;
use crate::runner::Runner;

/// The block flavor of a terminal.
const SHELL: &str = "com.superlogical.terminal.shell";

/// The connection state of a client that went away.
const LOST: &str = "lost";

/// The platform of a Rex app on a Mac.
const MACOS: &str = "macos";

/// The `rex` flag that stops it from starting a missing local server.
const NO_AUTOSTART: &str = "--autostart=false";

/// The bounds of a floating pane, as `[x, y, w, h]` fractions of its window.
const FLOATING_BOUNDS: [f64; 4] = [0.1, 0.1, 0.8, 0.8];

/// The label of the Rex session that holds the quick terminal.
const QUICK_TERMINAL: &str = "quick-terminal";

/// The Rex app action that shows or hides the quick terminal.
const TOGGLE_QUICK_TERMINAL: &str = "client.quick_terminal.toggle";

/// A Rex ID, given as a string or a number.
#[derive(Deserialize, serde::Serialize, Debug, Clone, PartialEq)]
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

/// The reply of `target.resolve`.
#[derive(Deserialize)]
struct Resolved {
    results: Vec<Resolution>,
}

/// The result of one `target.resolve` query.
#[derive(Deserialize)]
struct Resolution {
    target: Option<Target>,
}

/// What a `target.resolve` query matched.
#[derive(Deserialize)]
struct Target {
    label: String,
}

/// The reply of `session.create` and of `rex new`.
#[derive(Deserialize)]
struct Created {
    session_id: Id,
    // Decode the windows separately so a malformed layout reply still names the
    // session whose programs have already started. Older single-shell replies
    // do not include these fields.
    #[serde(default)]
    initial_windows: Value,
}

#[derive(Deserialize)]
struct CreatedWindow {
    window_id: Id,
    block_ids: Vec<Id>,
}

#[derive(Deserialize)]
struct CreatedLayer {
    block_ids: Vec<Id>,
}

/// The reply of `rex block inspect`.
#[derive(Deserialize)]
struct Inspected {
    block: InspectedBlock,
}

#[derive(Deserialize)]
struct InspectedBlock {
    window_id: Id,
}

/// The reply of `rex session inspect`. A session with no tabs has no `windows`.
#[derive(Deserialize)]
struct InspectedSession {
    #[serde(default)]
    windows: Vec<Value>,
}

#[derive(Deserialize)]
struct Focused {
    #[serde(rename = "revision")]
    _revision: u64,
}

/// What the TUI does with the Rex quick terminal after it switches the main window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum QuickTerminal {
    /// Shows the quick terminal again.
    Reopen,
    /// Leaves the quick terminal hidden.
    Hide,
}

/// The selected checkout and the configuration scope for opening its session.
pub struct SessionContext<'a> {
    pub label: &'a str,
    pub window: &'a str,
    pub worktree: &'a str,
    pub main: &'a str,
    pub home: Option<&'a Path>,
    /// The Rex block of the TUI.
    pub block: Option<&'a str>,
    pub quick_terminal: QuickTerminal,
}

/// Focus is retained only for a newly created template, until any command tab starts.
struct Opened {
    session: Id,
    focus: Option<Id>,
}

impl Opened {
    fn finish(&self, runner: &dyn Runner, context: &SessionContext<'_>) -> Result<(), String> {
        if let Some(block) = &self.focus {
            let _: Focused = call_in_session(
                runner,
                &self.session,
                "session.focus_block",
                json!({"block_id": block}),
            )
            .map_err(|error| partial_failure(&self.session, "final focus", error))?;
        }
        select_session(runner, context, &self.session)
    }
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

/// Opens the selected worktree's Rex session, applying its template only on creation.
/// An existing session with no tabs gets a shell tab.
pub fn open_session(runner: &dyn Runner, context: &SessionContext<'_>) -> Result<(), String> {
    if let Some(session) = find_session(runner, context.label)? {
        if !has_tabs(runner, &session)? {
            add_shell(runner, context, &session)?;
        }

        return select_session(runner, context, &session);
    }

    match template_path(context)? {
        Some(path) => create_template_session(runner, context, &path)?.finish(runner, context),
        None => {
            let session = create_session(runner, context.label, context.window, context.worktree)?;

            select_session(runner, context, &session)
        }
    }
}

/// Starts a command in a new tab. Without a template, a missing session is created with only this tab.
/// A new template's final focus follows this tab.
pub fn run_in_session(
    runner: &dyn Runner,
    context: &SessionContext<'_>,
    tab: &str,
    command: &[&str],
) -> Result<(), String> {
    if let Some(session) = find_session(runner, context.label)? {
        run_in_tab(runner, context, &session, tab, command)
            .map_err(|error| format!("rex run failed: {error}"))?;

        return select_session(runner, context, &session);
    }

    match template_path(context)? {
        Some(path) => {
            let opened = create_template_session(runner, context, &path)?;
            let step = format!("{tab} command (rex run)");

            run_in_tab(runner, context, &opened.session, tab, command)
                .map_err(|error| partial_failure(&opened.session, &step, error))?;

            opened.finish(runner, context)
        }
        None => {
            let session = create_command_session(runner, context, tab, command)?;

            select_session(runner, context, &session)
        }
    }
}

/// Runs `command` in a new tab of `session`, labelled `tab`.
fn run_in_tab(
    runner: &dyn Runner,
    context: &SessionContext<'_>,
    session: &Id,
    tab: &str,
    command: &[&str],
) -> Result<(), String> {
    let session_arg = session.to_string();
    let args: Vec<String> = [
        "run",
        "-s",
        &session_arg,
        "-c",
        context.worktree,
        "--label",
        tab,
        "--",
    ]
    .iter()
    .chain(command)
    .map(|arg| arg.to_string())
    .collect();

    runner.run("rex", &args).map(|_| ())
}

/// Opens a focused floating shell labelled `label` in `folder`, over the Rex window that holds the block `block`.
pub fn open_floating(
    runner: &dyn Runner,
    block: Option<&str>,
    label: &str,
    folder: &str,
) -> Result<(), String> {
    let block = block.ok_or("Jam Board TUI does not run in Rex")?;

    let inspect = ["block", "inspect", block, "--json"].map(str::to_string);
    let reply = runner
        .run("rex", &inspect)
        .map_err(|error| format!("rex block inspect failed: {error}"))?;
    let inspected: Inspected = serde_json::from_str(&reply)
        .map_err(|error| format!("Bad reply to rex block inspect: {error}"))?;

    let _: CreatedLayer = call_in_session(
        runner,
        &Id::Text(block.to_string()),
        "session.new_layer",
        json!({
            "window_id": inspected.block.window_id,
            "bounds": FLOATING_BOUNDS,
            "focus": true,
            "layout": {
                "block": {
                    "flavor": SHELL,
                    "label": label,
                    "options": { "cwd": folder }
                }
            }
        }),
    )?;

    Ok(())
}

/// The template file of the main checkout, if any.
fn template_path(context: &SessionContext<'_>) -> Result<Option<PathBuf>, String> {
    let home = context
        .home
        .ok_or("Cannot find home folder for Rex configuration")?;
    let entries = resolve_repo_entries(home).map_err(|error| error.to_string())?;

    let path = entries
        .into_iter()
        .find(|entry| entry.location == Path::new(context.main))
        .and_then(|entry| entry.rex_template);

    Ok(path)
}

/// Switches the main window of a connected Rex app to the session `session`.
/// From the quick terminal, it hides the quick terminal first, and shows it again unless `context` says to hide it.
fn select_session(
    runner: &dyn Runner,
    context: &SessionContext<'_>,
    session: &Id,
) -> Result<(), String> {
    let label = context.label;
    let client = app_client(runner)?
        .ok_or_else(|| format!("Rex session {label} exists, but no Rex app is connected"))?;

    let quick = match context.block {
        Some(block) => in_quick_terminal(runner, block)?,
        None => false,
    };

    if quick {
        perform(runner, &client, TOGGLE_QUICK_TERMINAL, &[])?;
    }

    perform(
        runner,
        &client,
        "session.select",
        &[format!("session_id={session}")],
    )?;

    if quick && context.quick_terminal == QuickTerminal::Reopen {
        perform(runner, &client, TOGGLE_QUICK_TERMINAL, &[])?;
    }

    Ok(())
}

/// Whether the Rex block `block` is in the quick terminal.
fn in_quick_terminal(runner: &dyn Runner, block: &str) -> Result<bool, String> {
    let reply: Resolved = call(
        runner,
        "target.resolve",
        json!({ "kinds": ["session"], "queries": [block] }),
    )?;

    let label = reply
        .results
        .into_iter()
        .next()
        .and_then(|result| result.target)
        .map(|target| target.label);

    Ok(label.as_deref() == Some(QUICK_TERMINAL))
}

/// Asks the Rex app `client` to perform `action` with the `KEY=VALUE` arguments `args`.
fn perform(runner: &dyn Runner, client: &Id, action: &str, args: &[String]) -> Result<(), String> {
    let mut command = vec![
        "-C".to_string(),
        client.to_string(),
        "do".to_string(),
        action.to_string(),
    ];
    command.extend_from_slice(args);

    runner
        .run("rex", &command)
        .map(|_| ())
        .map_err(|error| format!("rex do {action} failed: {error}"))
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

/// Creates the session of `context` with one tab labelled `tab`, which runs `command` in the worktree, and gives its ID.
fn create_command_session(
    runner: &dyn Runner,
    context: &SessionContext<'_>,
    tab: &str,
    command: &[&str],
) -> Result<Id, String> {
    let args: Vec<String> = [
        "new",
        context.label,
        "--window",
        tab,
        "--cwd",
        context.worktree,
        "--json",
        "--",
    ]
    .iter()
    .chain(command)
    .map(|arg| arg.to_string())
    .collect();

    let reply = runner
        .run("rex", &args)
        .map_err(|error| format!("rex new failed: {error}"))?;
    let created: Created =
        serde_json::from_str(&reply).map_err(|error| format!("Bad reply to rex new: {error}"))?;

    Ok(created.session_id)
}

/// Whether `session` holds at least one tab.
fn has_tabs(runner: &dyn Runner, session: &Id) -> Result<bool, String> {
    let inspect = ["session", "inspect", &session.to_string(), "--json"].map(str::to_string);

    let reply = runner
        .run("rex", &inspect)
        .map_err(|error| format!("rex session inspect failed: {error}"))?;
    let inspected: InspectedSession = serde_json::from_str(&reply)
        .map_err(|error| format!("Bad reply to rex session inspect: {error}"))?;

    Ok(!inspected.windows.is_empty())
}

/// Adds a shell tab in the worktree to `session`, labelled with the window of `context`.
fn add_shell(
    runner: &dyn Runner,
    context: &SessionContext<'_>,
    session: &Id,
) -> Result<(), String> {
    let args = [
        "window",
        "new",
        context.window,
        "-s",
        &session.to_string(),
        "-c",
        context.worktree,
        "--json",
    ]
    .map(str::to_string);

    runner
        .run("rex", &args)
        .map(|_| ())
        .map_err(|error| format!("rex window new failed: {error}"))
}

/// All errors after creation retain the session and its already-running programs.
fn partial_failure(session: &Id, step: &str, error: impl fmt::Display) -> String {
    format!(
        "Rex template {step} failed in surviving session {session}: {error}. Started programs are preserved"
    )
}

fn valid_id(id: &Id) -> Result<(), String> {
    if matches!(id, Id::Text(text) if text.trim().is_empty()) {
        Err("Rex returned a blank id".to_string())
    } else {
        Ok(())
    }
}

/// Associates returned ids with template ids in before/after traversal order.
fn record_blocks(
    blocks: &mut HashMap<String, Id>,
    names: Vec<&str>,
    ids: Vec<Id>,
) -> Result<(), String> {
    if names.len() != ids.len() {
        return Err(format!(
            "expected {} block ids, received {}",
            names.len(),
            ids.len()
        ));
    }
    for (name, id) in names.into_iter().zip(ids) {
        valid_id(&id)?;
        if blocks
            .values()
            .any(|existing| existing.to_string() == id.to_string())
        {
            return Err(format!("Rex returned duplicate block id {id}"));
        }
        blocks.insert(name.to_string(), id);
    }
    Ok(())
}

fn create_template_session(
    runner: &dyn Runner,
    context: &SessionContext<'_>,
    path: &Path,
) -> Result<Opened, String> {
    let template = Template::read(path)?;
    let worktree = Path::new(context.worktree);
    if !worktree.is_absolute() || !worktree.is_dir() {
        return Err(format!(
            "Rex template worktree {} must be an existing absolute directory",
            worktree.display()
        ));
    }
    let reply: Created = call(
        runner,
        "session.create",
        json!({
            "label": context.label,
            "initial_windows": [{
                "window_label": context.window,
                "layout": template.layout(context.worktree)
            }]
        }),
    )?;
    let session = reply.session_id;
    let initial_error = |error| partial_failure(&session, "initial window reply", error);
    valid_id(&session).map_err(&initial_error)?;
    let mut windows: Vec<CreatedWindow> = serde_json::from_value(reply.initial_windows)
        .map_err(|error| initial_error(error.to_string()))?;
    if windows.len() != 1 {
        return Err(initial_error(format!(
            "expected one window, received {}",
            windows.len()
        )));
    }
    let window = windows.remove(0);
    valid_id(&window.window_id).map_err(&initial_error)?;
    let mut blocks = HashMap::new();
    record_blocks(&mut blocks, template.pane_ids(), window.block_ids).map_err(&initial_error)?;

    for (index, floating) in template.floating().iter().enumerate() {
        let step = format!("floating layer {} (session.new_layer)", index + 1);
        let result: Result<CreatedLayer, String> = call_in_session(
            runner,
            &session,
            "session.new_layer",
            json!({
                "window_id": window.window_id,
                "bounds": floating.bounds(),
                "layout": floating.layout(context.worktree),
            }),
        );
        let layer = result.map_err(|error| partial_failure(&session, &step, error))?;
        record_blocks(&mut blocks, floating.pane_ids(), layer.block_ids)
            .map_err(|error| partial_failure(&session, &step, error))?;
    }

    Ok(Opened {
        session,
        focus: blocks.remove(template.focus()),
    })
}

/// Each CLI invocation attaches independently; attachment in another process is insufficient.
fn call_in_session<T: DeserializeOwned>(
    runner: &dyn Runner,
    session: &Id,
    method: &str,
    args: Value,
) -> Result<T, String> {
    let command = vec![
        "api".to_string(),
        "call".to_string(),
        "-s".to_string(),
        session.to_string(),
        method.to_string(),
        args.to_string(),
    ];
    let reply = runner
        .run("rex", &command)
        .map_err(|error| format!("rex api call {method} failed: {error}"))?;
    serde_json::from_str(&reply)
        .map_err(|error| format!("Bad reply to rex api call {method}: {error}"))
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

    fn open_session(
        runner: &dyn Runner,
        label: &str,
        window: &str,
        worktree: &str,
    ) -> Result<(), String> {
        let home = tempfile::tempdir().unwrap();
        super::open_session(
            runner,
            &SessionContext {
                label,
                window,
                worktree,
                main: "/main",
                home: Some(home.path()),
                block: None,
                quick_terminal: QuickTerminal::Reopen,
            },
        )
    }

    fn run_in_session(
        runner: &dyn Runner,
        label: &str,
        window: &str,
        worktree: &str,
        tab: &str,
        command: &[&str],
    ) -> Result<(), String> {
        let home = tempfile::tempdir().unwrap();
        super::run_in_session(
            runner,
            &SessionContext {
                label,
                window,
                worktree,
                main: "/main",
                home: Some(home.path()),
                block: None,
                quick_terminal: QuickTerminal::Reopen,
            },
            tab,
            command,
        )
    }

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

        fn run_in(
            &self,
            _folder: &str,
            _program: &str,
            _args: &[String],
        ) -> Result<String, String> {
            unreachable!("Rex calls never run in a folder")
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

    fn inspect(session: &str) -> Vec<String> {
        words(&["rex", "session", "inspect", session, "--json"])
    }

    /// A `rex session inspect` reply of a session with one tab.
    const ONE_TAB: &str = r#"{"session_id":"s1","windows":[{"window_id":"w1"}]}"#;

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
        let runner = StubRunner::new(&[
            ("session.list", sessions),
            ("inspect", ONE_TAB),
            ("client.list", reply),
        ]);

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
            ("inspect", ONE_TAB),
            (
                "client.list",
                clients(&[("c1", "connected", "macos")]).as_str(),
            ),
        ]);

        assert_eq!(open_session(&runner, LABEL, "feat", "/w/feat"), Ok(()));

        assert_eq!(
            runner.calls(),
            vec![
                list_sessions(),
                inspect("s2"),
                list_clients(),
                select("c1", "s2")
            ]
        );
    }

    #[test]
    fn an_existing_session_with_no_tabs_gets_a_shell_tab() {
        for inspected in [
            json!({"session_id": "s2"}),
            json!({"session_id": "s2", "windows": []}),
        ] {
            let runner = RecordedRunner::new(vec![
                Ok(json!({"sessions": [{"session_id": "s2", "label": LABEL}]})),
                Ok(inspected),
                Ok(json!({"window_id": "w1", "block_ids": ["b1"], "revision": 3})),
                Ok(json!({"clients": [{"client_id": "c1"}]})),
                Ok(json!({})),
            ]);

            assert_eq!(open_session(&runner, LABEL, "feat", "/w/feat x"), Ok(()));

            assert_eq!(
                runner.calls(),
                vec![
                    list_sessions(),
                    inspect("s2"),
                    words(&[
                        "rex",
                        "window",
                        "new",
                        "feat",
                        "-s",
                        "s2",
                        "-c",
                        "/w/feat x",
                        "--json"
                    ]),
                    list_clients(),
                    select("c1", "s2")
                ]
            );
        }
    }

    #[test]
    fn a_failure_to_inspect_or_add_a_tab_names_the_command() {
        for (replies, message) in [
            (
                vec![Err("no server")],
                "rex session inspect failed: no server",
            ),
            (
                vec![Ok(json!({"windows": 1}))],
                "Bad reply to rex session inspect: ",
            ),
            (
                vec![Ok(json!({"session_id": "s2"})), Err("no server")],
                "rex window new failed: no server",
            ),
        ] {
            let calls = replies.len() + 1;
            let sessions = json!({"sessions": [{"session_id": "s2", "label": LABEL}]});
            let runner =
                RecordedRunner::new(std::iter::once(Ok(sessions)).chain(replies).collect());

            let error = open_session(&runner, LABEL, "feat", "/w/feat").unwrap_err();

            assert!(error.starts_with(message), "{error}");
            assert_eq!(runner.calls().len(), calls);
        }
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
    fn run_in_session_creates_a_missing_session_with_only_the_command_tab() {
        let runner = RecordedRunner::new(vec![
            Ok(json!({"sessions": []})),
            Ok(json!({"session_id": "s9", "initial_windows": [{"window_id": "w1"}]})),
            Ok(json!({"clients": [{"client_id": "c1"}]})),
            Ok(json!({})),
        ]);

        let result = run_in_session(
            &runner,
            LABEL,
            "feat",
            "/w/feat x",
            "review",
            &["claude", "/jam:review"],
        );

        assert_eq!(result, Ok(()));
        assert_eq!(
            runner.calls(),
            vec![
                list_sessions(),
                words(&[
                    "rex",
                    "new",
                    LABEL,
                    "--window",
                    "review",
                    "--cwd",
                    "/w/feat x",
                    "--json",
                    "--",
                    "claude",
                    "/jam:review"
                ]),
                list_clients(),
                select("c1", "s9")
            ]
        );
    }

    #[test]
    fn a_failure_to_create_a_session_with_a_command_names_the_command() {
        for (reply, message) in [
            (Err("no server"), "rex new failed: no server"),
            (Ok(json!({})), "Bad reply to rex new: "),
        ] {
            let runner = RecordedRunner::new(vec![Ok(json!({"sessions": []})), reply]);

            let error = run_in_session(&runner, LABEL, "feat", "/w/feat", "claude", &["claude"])
                .unwrap_err();

            assert!(error.starts_with(message), "{error}");
            assert_eq!(runner.calls().len(), 2);
        }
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
            let runner = StubRunner::new(&[
                ("session.list", sessions),
                ("inspect", ONE_TAB),
                ("client.list", reply.as_str()),
            ]);

            assert_eq!(
                open_session(&runner, LABEL, "feat", "/w/feat"),
                Err("Rex session me@o/r/feat exists, but no Rex app is connected".to_string())
            );
            assert_eq!(
                runner.calls(),
                vec![list_sessions(), inspect("s1"), list_clients()]
            );
        }
    }

    /// The calls of opening the existing session `s1` from the TUI in the block `b1`, whose session is labelled `pane_session`.
    fn open_from_block(pane_session: &str, quick_terminal: QuickTerminal) -> Vec<Vec<String>> {
        let sessions = r#"{"sessions":[{"session_id":"s1","label":"me@o/r/feat"}]}"#;
        let resolved = json!({
            "results": [{
                "query": "b1",
                "status": "resolved",
                "target": { "kind": "session", "session_id": "s9", "label": pane_session }
            }]
        })
        .to_string();
        let runner = StubRunner::new(&[
            ("session.list", sessions),
            ("inspect", ONE_TAB),
            (
                "client.list",
                clients(&[("c1", "connected", "macos")]).as_str(),
            ),
            ("target.resolve", resolved.as_str()),
        ]);
        let home = tempfile::tempdir().unwrap();
        let context = SessionContext {
            label: LABEL,
            window: "feat",
            worktree: "/w/feat",
            main: "/main",
            home: Some(home.path()),
            block: Some("b1"),
            quick_terminal,
        };

        assert_eq!(super::open_session(&runner, &context), Ok(()));

        runner.calls()
    }

    /// The `target.resolve` call of the session that holds the block `b1`.
    fn resolve_block() -> Vec<String> {
        words(&[
            "rex",
            "api",
            "call",
            "target.resolve",
            r#"{"kinds":["session"],"queries":["b1"]}"#,
        ])
    }

    /// The call that shows or hides the quick terminal of the client `c1`.
    fn toggle() -> Vec<String> {
        words(&["rex", "-C", "c1", "do", "client.quick_terminal.toggle"])
    }

    #[test]
    fn the_quick_terminal_hides_while_the_main_window_switches_then_shows_again() {
        assert_eq!(
            open_from_block("quick-terminal", QuickTerminal::Reopen),
            vec![
                list_sessions(),
                inspect("s1"),
                list_clients(),
                resolve_block(),
                toggle(),
                select("c1", "s1"),
                toggle(),
            ]
        );
    }

    #[test]
    fn the_quick_terminal_stays_hidden_when_asked() {
        assert_eq!(
            open_from_block("quick-terminal", QuickTerminal::Hide),
            vec![
                list_sessions(),
                inspect("s1"),
                list_clients(),
                resolve_block(),
                toggle(),
                select("c1", "s1"),
            ]
        );
    }

    #[test]
    fn another_window_switches_without_touching_the_quick_terminal() {
        assert_eq!(
            open_from_block("jam-board", QuickTerminal::Reopen),
            vec![
                list_sessions(),
                inspect("s1"),
                list_clients(),
                resolve_block(),
                select("c1", "s1"),
            ]
        );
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
    fn open_floating_adds_a_focused_shell_layer_to_the_window_of_the_block() {
        let runner = RecordedRunner::new(vec![
            Ok(json!({"block": {"block_id": "b1", "window_id": "w7"}})),
            Ok(json!({"layer_id": "l1", "block_ids": ["b2"], "revision": 3})),
        ]);

        assert_eq!(
            open_floating(&runner, Some("b1"), "feat", "/w/feat x"),
            Ok(())
        );

        let calls = runner.calls();

        assert_eq!(calls.len(), 2, "{calls:?}");
        assert_eq!(
            calls[0],
            words(&["rex", "block", "inspect", "b1", "--json"])
        );
        assert_eq!(
            calls[1][..6],
            words(&["rex", "api", "call", "-s", "b1", "session.new_layer"])
        );
        assert_eq!(
            serde_json::from_str::<Value>(&calls[1][6]).unwrap(),
            json!({
                "window_id": "w7",
                "bounds": [0.1, 0.1, 0.8, 0.8],
                "focus": true,
                "layout": terminal("feat", "/w/feat x", None)
            })
        );
    }

    #[test]
    fn open_floating_outside_rex_is_an_error() {
        let runner = RecordedRunner::new(vec![]);

        assert_eq!(
            open_floating(&runner, None, "feat", "/w/feat"),
            Err("Jam Board TUI does not run in Rex".to_string())
        );
        assert!(runner.calls().is_empty());
    }

    #[test]
    fn open_floating_fails_on_a_bad_inspect_reply() {
        let runner = RecordedRunner::new(vec![Ok(json!({"block": {}}))]);

        let result = open_floating(&runner, Some("b1"), "feat", "/w/feat");

        assert!(
            result
                .as_ref()
                .is_err_and(|error| error.starts_with("Bad reply to rex block inspect: ")),
            "{result:?}"
        );
        assert_eq!(runner.calls().len(), 1);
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

    /// Each reply belongs to exactly one recorded invocation, including failures.
    struct RecordedRunner {
        replies: Mutex<std::collections::VecDeque<Result<String, String>>>,
        calls: Mutex<Vec<Vec<String>>>,
    }

    impl RecordedRunner {
        fn new(replies: Vec<Result<Value, &str>>) -> Self {
            Self {
                replies: Mutex::new(
                    replies
                        .into_iter()
                        .map(|reply| reply.map(|value| value.to_string()).map_err(str::to_string))
                        .collect(),
                ),
                calls: Mutex::new(Vec::new()),
            }
        }

        fn calls(&self) -> Vec<Vec<String>> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl Runner for RecordedRunner {
        fn run(&self, program: &str, args: &[String]) -> Result<String, String> {
            let mut call = vec![program.to_string()];
            call.extend_from_slice(args);
            self.calls.lock().unwrap().push(call);
            self.replies
                .lock()
                .unwrap()
                .pop_front()
                .expect("unexpected Rex invocation")
        }

        fn run_in(
            &self,
            _folder: &str,
            _program: &str,
            _args: &[String],
        ) -> Result<String, String> {
            unreachable!("Rex calls never run in a folder")
        }
    }

    struct TemplateHome {
        home: tempfile::TempDir,
        main: String,
        worktree: String,
        path: std::path::PathBuf,
    }

    impl TemplateHome {
        fn new(focus: &str) -> Self {
            let home = tempfile::tempdir().unwrap();
            let main = home.path().join("Code/o/r/main");
            let worktree = home.path().join("Code/o/r/feature with spaces");
            let path = home.path().join("Sources/shared template.json");
            std::fs::create_dir_all(&main).unwrap();
            std::fs::create_dir_all(&worktree).unwrap();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::create_dir_all(home.path().join(".jam-factory")).unwrap();
            std::fs::write(
                home.path().join(".jam-factory/config.json"),
                json!({
                    "repos": {
                        "another/repo": {"rexTemplate": "missing.json"},
                        "o/r": {"location": main, "rexTemplate": "shared template.json"}
                    }
                })
                .to_string(),
            )
            .unwrap();
            std::fs::write(&path, json!({
                "layout": {"split": {
                    "direction": "horizontal", "ratio": 0.6,
                    "before": {"block": {"id": "agent", "command": ["/bin/agent tool", "argument with spaces", "", "$HOME"]}},
                    "after": {"split": {
                        "direction": "vertical",
                        "before": {"block": {"id": "shell"}},
                        "after": {"block": {"id": "tests", "command": ["cargo", "test"]}}
                    }}
                }},
                "floating": [{
                    "bounds": [0.1, 0.2, 0.8, 0.6],
                    "layout": {"split": {
                        "direction": "vertical", "ratio": 0.7,
                        "before": {"block": {"id": "logs", "command": ["tail", "-f", "a log"]}},
                        "after": {"block": {"id": "notes"}}
                    }}
                }, {
                    "bounds": [0.0, 0.0, 1.0, 1.0],
                    "layout": {"block": {"id": "monitor", "command": ["monitor", ""]}}
                }],
                "focus": focus
            }).to_string()).unwrap();
            Self {
                home,
                main: main.to_str().unwrap().to_string(),
                worktree: worktree.to_str().unwrap().to_string(),
                path,
            }
        }

        fn context(&self) -> SessionContext<'_> {
            SessionContext {
                label: LABEL,
                window: "feat",
                worktree: &self.worktree,
                main: &self.main,
                home: Some(self.home.path()),
                block: None,
                quick_terminal: QuickTerminal::Reopen,
            }
        }
    }

    fn template_replies() -> Vec<Result<Value, &'static str>> {
        vec![
            Ok(json!({"sessions": []})),
            Ok(json!({"session_id": "new-session", "initial_windows": [{
                "window_id": 90, "block_ids": [101, "shell-returned", 103]
            }]})),
            Ok(json!({"layer_id": "l1", "block_ids": ["logs-returned", 105]})),
            Ok(json!({"layer_id": "l2", "block_ids": ["monitor-returned"]})),
            Ok(json!({"revision": 4})),
            Ok(json!({"clients": [{"client_id": "app"}]})),
            Ok(json!({})),
        ]
    }

    fn scoped(method: &str, args: Value) -> Vec<String> {
        words(&[
            "rex",
            "api",
            "call",
            "-s",
            "new-session",
            method,
            &args.to_string(),
        ])
    }

    fn terminal(id: &str, cwd: &str, command: Option<&[&str]>) -> Value {
        let mut options = json!({"cwd": cwd});
        if let Some(command) = command {
            options["command"] = json!(command);
        }
        json!({"block": {"flavor": SHELL, "label": id, "options": options}})
    }

    #[test]
    fn creates_nested_template_then_floating_layers_and_focuses_returned_tiled_or_floating_id() {
        for (focus, returned) in [
            ("agent", json!(101)),
            ("shell", json!("shell-returned")),
            ("tests", json!(103)),
            ("logs", json!("logs-returned")),
            ("notes", json!(105)),
            ("monitor", json!("monitor-returned")),
        ] {
            let fixture = TemplateHome::new(focus);
            let runner = RecordedRunner::new(template_replies());
            assert_eq!(super::open_session(&runner, &fixture.context()), Ok(()));
            let calls = runner.calls();
            assert_eq!(calls.len(), 7, "{calls:?}");
            assert_eq!(calls[0], list_sessions());
            assert_eq!(
                calls[1][..4],
                words(&["rex", "api", "call", "session.create"])
            );
            let cwd = fixture.worktree.as_str();
            assert_eq!(
                serde_json::from_str::<Value>(&calls[1][4]).unwrap(),
                json!({
                    "label": LABEL, "initial_windows": [{"window_label": "feat", "layout": {"split": {
                        "direction": "horizontal", "ratio": 0.6,
                        "before": terminal("agent", cwd, Some(&["/bin/agent tool", "argument with spaces", "", "$HOME"])),
                        "after": {"split": {"direction": "vertical", "ratio": 0.5,
                            "before": terminal("shell", cwd, None),
                            "after": terminal("tests", cwd, Some(&["cargo", "test"]))
                        }}
                    }}}]
                })
            );
            assert_eq!(
                calls[2],
                scoped(
                    "session.new_layer",
                    json!({
                        "window_id": 90, "bounds": [0.1, 0.2, 0.8, 0.6],
                        "layout": {"split": {"direction": "vertical", "ratio": 0.7,
                            "before": terminal("logs", cwd, Some(&["tail", "-f", "a log"])),
                            "after": terminal("notes", cwd, None)
                        }}
                    })
                )
            );
            assert_eq!(
                calls[3],
                scoped(
                    "session.new_layer",
                    json!({
                        "window_id": 90, "bounds": [0.0, 0.0, 1.0, 1.0],
                        "layout": terminal("monitor", cwd, Some(&["monitor", ""]))
                    })
                )
            );
            assert_eq!(
                calls[4],
                scoped("session.focus_block", json!({"block_id": returned}))
            );
            assert_eq!(calls[5], list_clients());
            assert_eq!(calls[6], select("app", "new-session"));
        }
    }

    #[test]
    fn template_focus_follows_the_review_command_only_when_the_session_is_new() {
        let fixture = TemplateHome::new("notes");
        let mut replies = template_replies();
        replies.insert(4, Ok(json!({})));
        let runner = RecordedRunner::new(replies);
        assert_eq!(
            super::run_in_session(
                &runner,
                &fixture.context(),
                "review",
                &["claude", "/jam:review"]
            ),
            Ok(())
        );
        let calls = runner.calls();
        assert_eq!(
            calls[4],
            words(&[
                "rex",
                "run",
                "-s",
                "new-session",
                "-c",
                &fixture.worktree,
                "--label",
                "review",
                "--",
                "claude",
                "/jam:review"
            ])
        );
        assert_eq!(
            calls[5],
            scoped("session.focus_block", json!({"block_id": 105}))
        );
        assert_eq!(calls[7], select("app", "new-session"));
    }

    #[test]
    fn a_failed_command_tab_names_rex_run_and_the_surviving_template_session() {
        let fixture = TemplateHome::new("notes");
        let existing = json!({"sessions": [{"session_id": "existing", "label": LABEL}]});

        let mut created = template_replies();
        created.truncate(4);
        created.push(Err("no server"));

        for (replies, message) in [
            (
                vec![Ok(existing), Err("no server")],
                "rex run failed: no server",
            ),
            (
                created,
                "Rex template claude command (rex run) failed in surviving session new-session: no server",
            ),
        ] {
            let calls = replies.len();
            let runner = RecordedRunner::new(replies);

            let error = super::run_in_session(&runner, &fixture.context(), "claude", &["claude"])
                .unwrap_err();

            assert!(error.starts_with(message), "{error}");
            assert_eq!(runner.calls().len(), calls);
        }
    }

    #[test]
    fn existing_sessions_skip_missing_invalid_and_unreadable_templates_and_config() {
        let fixture = TemplateHome::new("notes");
        for contents in [
            None,
            Some("bad json"),
            Some("directory"),
            Some("bad config"),
        ] {
            if fixture.path.is_file() {
                std::fs::remove_file(&fixture.path).unwrap();
            }
            if fixture.path.is_dir() {
                std::fs::remove_dir(&fixture.path).unwrap();
            }
            match contents {
                Some("directory") => std::fs::create_dir(&fixture.path).unwrap(),
                Some("bad config") => std::fs::write(
                    fixture.home.path().join(".jam-factory/config.json"),
                    "bad config",
                )
                .unwrap(),
                Some(contents) => std::fs::write(&fixture.path, contents).unwrap(),
                None => (),
            }
            for review in [false, true] {
                let mut replies = vec![Ok(
                    json!({"sessions": [{"session_id": "existing", "label": LABEL}]}),
                )];
                replies.push(Ok(if review {
                    json!({})
                } else {
                    json!({"windows": [{"window_id": "w1"}]})
                }));
                replies.extend([
                    Ok(json!({"clients": [{"client_id": "app"}]})),
                    Ok(json!({})),
                ]);
                let runner = RecordedRunner::new(replies);
                let result = if review {
                    super::run_in_session(
                        &runner,
                        &fixture.context(),
                        "review",
                        &["claude", "/jam:review"],
                    )
                } else {
                    super::open_session(&runner, &fixture.context())
                };
                assert_eq!(result, Ok(()));
                let calls = runner.calls();
                assert_eq!(calls.len(), 4);
                assert_eq!(calls.last(), Some(&select("app", "existing")));
                assert!(calls.iter().all(|call| !call.iter().any(|arg| {
                    ["session.create", "session.new_layer", "session.focus_block"]
                        .contains(&arg.as_str())
                })));
            }
        }
    }

    #[test]
    fn invalid_unreadable_templates_and_missing_worktrees_fail_before_creation() {
        for failure in [
            "missing",
            "invalid",
            "directory",
            "worktree",
            "relative worktree",
            "file worktree",
        ] {
            let fixture = TemplateHome::new("notes");
            let mut context = fixture.context();
            match failure {
                "missing" => std::fs::remove_file(&fixture.path).unwrap(),
                "invalid" => std::fs::write(
                    &fixture.path,
                    r#"{"layout":{"block":{"id":"a"}},"focus":"unknown"}"#,
                )
                .unwrap(),
                "directory" => {
                    std::fs::remove_file(&fixture.path).unwrap();
                    std::fs::create_dir(&fixture.path).unwrap();
                }
                "worktree" => std::fs::remove_dir(&fixture.worktree).unwrap(),
                "relative worktree" => context.worktree = "relative",
                "file worktree" => {
                    std::fs::remove_dir(&fixture.worktree).unwrap();
                    std::fs::write(&fixture.worktree, "file").unwrap();
                }
                _ => unreachable!(),
            }
            let runner = RecordedRunner::new(vec![Ok(json!({"sessions": []}))]);
            let error = super::open_session(&runner, &context).unwrap_err();
            let path = if failure.contains("worktree") {
                context.worktree
            } else {
                fixture.path.to_str().unwrap()
            };
            assert!(error.contains(path), "{failure}: {error}");
            assert_eq!(runner.calls(), vec![list_sessions()]);
        }
    }

    #[test]
    fn partial_template_failures_identify_the_step_and_session_and_stop() {
        for (failed_call, reply, step) in [
            (
                1,
                Ok(json!({"session_id": "new-session"})),
                "initial window",
            ),
            (
                1,
                Ok(
                    json!({"session_id": "new-session", "initial_windows": [{"window_id": 90, "block_ids": [1]}]}),
                ),
                "initial window",
            ),
            (
                1,
                Ok(
                    json!({"session_id": "new-session", "initial_windows": [{"window_id": "", "block_ids": [1, 2, 3]}]}),
                ),
                "initial window",
            ),
            (
                2,
                Ok(json!({"layer_id": "l1", "block_ids": [1]})),
                "floating layer 1",
            ),
            (
                2,
                Ok(json!({"layer_id": "l1", "block_ids": [null, 2]})),
                "floating layer 1",
            ),
            (
                2,
                Ok(json!({"layer_id": "l1", "block_ids": ["", 2]})),
                "floating layer 1",
            ),
            (
                2,
                Ok(json!({"layer_id": "l1", "block_ids": [101, 2]})),
                "floating layer 1",
            ),
            (3, Err("creator failed"), "floating layer 2"),
            (3, Ok(json!({"layer_id": "l2"})), "floating layer 2"),
            (4, Err("focus failed"), "final focus"),
            (4, Ok(json!({})), "final focus"),
        ] {
            let fixture = TemplateHome::new("notes");
            let mut replies = template_replies();
            replies[failed_call] = reply;
            replies.truncate(failed_call + 1);
            let runner = RecordedRunner::new(replies);
            let error = super::open_session(&runner, &fixture.context()).unwrap_err();
            assert!(
                error.contains("new-session") && error.contains(step),
                "{error}"
            );
            let calls = runner.calls();
            assert_eq!(calls.len(), failed_call + 1, "{calls:?}");
            assert_eq!(
                calls
                    .iter()
                    .filter(|call| call.iter().any(|arg| arg == "session.create"))
                    .count(),
                1
            );
            assert!(calls.iter().all(|call| !call.iter().any(|arg| {
                ["session.destroy", "client.list", "session.select"].contains(&arg.as_str())
            })));
        }
    }
}
