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

//! Reads the states of the Claude and Codex agents in the Rex sessions, with the local `rex` CLI.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;

use crate::rex::NO_AUTOSTART;
use crate::runner::Runner;

/// The Lua script that lists the program status records of every labelled Rex session.
const SCRIPT: &str = include_str!("agents.lua");

/// The name prefixes of the agent programs.
const AGENTS: [&str; 2] = ["claude", "codex"];

/// The state of an agent, from the least to the most urgent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AgentState {
    Idle,
    Working,
    Done,
    Blocked,
    Error,
}

/// A program status record of a Rex session.
#[derive(Deserialize)]
struct Record {
    label: String,
    state: String,
    app: Option<String>,
    owner: Option<String>,
}

impl Record {
    /// Whether the app or the owner of the record is an agent program.
    fn is_agent(&self) -> bool {
        [&self.app, &self.owner]
            .into_iter()
            .flatten()
            .any(|name| AGENTS.iter().any(|agent| name.starts_with(agent)))
    }
}

/// The most urgent agent state per Rex session label. Labels without an agent record are absent. A missing Rex server is not started.
pub fn agent_states(runner: &dyn Runner) -> Result<HashMap<String, AgentState>, String> {
    let args = ["do", NO_AUTOSTART, "-e", SCRIPT, "--json"].map(String::from);

    let reply = runner
        .run("rex", &args)
        .map_err(|error| format!("rex do failed: {error}"))?;

    let records = records(&reply).map_err(|error| format!("Bad reply to rex do: {error}"))?;

    let mut states: HashMap<String, AgentState> = HashMap::new();

    for record in records.into_iter().filter(Record::is_agent) {
        let state = state(&record.state);
        let most_urgent = states.entry(record.label).or_insert(state);
        *most_urgent = (*most_urgent).max(state);
    }

    Ok(states)
}

/// The records of the script reply `text`. An empty object is no records.
fn records(text: &str) -> Result<Vec<Record>, String> {
    let reply: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;

    match reply.get("records") {
        Some(Value::Object(map)) if map.is_empty() => Ok(Vec::new()),
        Some(records @ Value::Array(_)) => {
            Vec::<Record>::deserialize(records).map_err(|error| error.to_string())
        }
        _ => Err("records is not a list".to_string()),
    }
}

/// The agent state of the Rex program state `text`. An unknown state is idle.
fn state(text: &str) -> AgentState {
    match text {
        "working" => AgentState::Working,
        "done" => AgentState::Done,
        "blocked" => AgentState::Blocked,
        "error" => AgentState::Error,
        _ => AgentState::Idle,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde_json::json;

    use super::*;

    /// A runner that records its calls and gives the same reply to each.
    struct StubRunner {
        reply: Result<String, String>,
        calls: Mutex<Vec<Vec<String>>>,
    }

    impl StubRunner {
        fn new(reply: Result<&str, &str>) -> StubRunner {
            StubRunner {
                reply: reply.map(str::to_string).map_err(str::to_string),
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

            self.reply.clone()
        }
    }

    /// A record of the script reply, without the fields that are `None`.
    fn record(label: &str, state: &str, app: Option<&str>, owner: Option<&str>) -> Value {
        let mut record = json!({ "label": label, "state": state });

        if let Some(app) = app {
            record["app"] = json!(app);
        }
        if let Some(owner) = owner {
            record["owner"] = json!(owner);
        }

        record
    }

    /// The agent states of a script reply with `records`.
    fn states(records: Vec<Value>) -> Result<HashMap<String, AgentState>, String> {
        let reply = json!({ "records": records }).to_string();

        agent_states(&StubRunner::new(Ok(&reply)))
    }

    /// A map of `entries`.
    fn map(entries: &[(&str, AgentState)]) -> HashMap<String, AgentState> {
        entries
            .iter()
            .map(|(label, state)| (label.to_string(), *state))
            .collect()
    }

    #[test]
    fn the_script_runs_through_rex_do_without_autostart() {
        let runner = StubRunner::new(Ok(r#"{"records":[]}"#));

        assert_eq!(agent_states(&runner), Ok(HashMap::new()));

        let call = ["rex", "do", "--autostart=false", "-e", SCRIPT, "--json"].map(String::from);

        assert_eq!(runner.calls(), vec![call.to_vec()]);
    }

    #[test]
    fn the_most_urgent_agent_state_wins_per_label() {
        let records = vec![
            record("a@o/r/x", "idle", Some("claude-code"), None),
            record("a@o/r/x", "blocked", None, Some("codex")),
            record("a@o/r/x", "done", Some("claude"), None),
            record("a@o/r/y", "working", Some("claude-code"), None),
        ];

        assert_eq!(
            states(records),
            Ok(map(&[
                ("a@o/r/x", AgentState::Blocked),
                ("a@o/r/y", AgentState::Working)
            ]))
        );
    }

    #[test]
    fn error_outranks_blocked() {
        let error = record("a@o/r/x", "error", Some("claude-code"), None);
        let blocked = record("a@o/r/x", "blocked", Some("claude-code"), None);

        let expected = Ok(map(&[("a@o/r/x", AgentState::Error)]));

        assert_eq!(states(vec![error.clone(), blocked.clone()]), expected);
        assert_eq!(states(vec![blocked, error]), expected);
    }

    #[test]
    fn done_outranks_working() {
        let done = record("a@o/r/x", "done", Some("claude-code"), None);
        let working = record("a@o/r/x", "working", Some("claude-code"), None);

        let expected = Ok(map(&[("a@o/r/x", AgentState::Done)]));

        assert_eq!(states(vec![done.clone(), working.clone()]), expected);
        assert_eq!(states(vec![working, done]), expected);
    }

    #[test]
    fn working_outranks_idle() {
        let working = record("a@o/r/x", "working", Some("claude-code"), None);
        let idle = record("a@o/r/x", "idle", Some("claude-code"), None);

        let expected = Ok(map(&[("a@o/r/x", AgentState::Working)]));

        assert_eq!(states(vec![working.clone(), idle.clone()]), expected);
        assert_eq!(states(vec![idle, working]), expected);
    }

    #[test]
    fn only_claude_and_codex_records_count() {
        let others = vec![
            record("a@o/r/x", "working", Some("cargo"), None),
            record("a@o/r/x", "blocked", None, Some("make")),
            record("a@o/r/x", "done", None, None),
        ];

        assert_eq!(states(others), Ok(HashMap::new()));

        let owned = vec![record("a@o/r/x", "idle", None, Some("claude"))];

        assert_eq!(states(owned), Ok(map(&[("a@o/r/x", AgentState::Idle)])));
    }

    #[test]
    fn an_unknown_state_is_idle() {
        let records = vec![record("a@o/r/x", "paused", Some("claude-code"), None)];

        assert_eq!(states(records), Ok(map(&[("a@o/r/x", AgentState::Idle)])));
    }

    #[test]
    fn an_empty_lua_table_is_no_records() {
        let runner = StubRunner::new(Ok(r#"{"records":{}}"#));

        assert_eq!(agent_states(&runner), Ok(HashMap::new()));
    }

    #[test]
    fn a_failed_or_malformed_reply_is_an_error() {
        let failed = agent_states(&StubRunner::new(Err("rex not found")));

        assert_eq!(failed, Err("rex do failed: rex not found".to_string()));

        for reply in [
            "not json",
            r#"{"records":3}"#,
            r#"{"records":{"a":1}}"#,
            r#"{"other":[]}"#,
        ] {
            let result = agent_states(&StubRunner::new(Ok(reply)));

            assert!(
                result
                    .as_ref()
                    .is_err_and(|error| error.starts_with("Bad reply to rex do: ")),
                "{reply}: {result:?}"
            );
        }
    }
}
