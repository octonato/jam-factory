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

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use jam_board::agents::{AgentState, agent_states};
use serde_json::Value;
use tempfile::TempDir;

/// The path of the `claude-plugin/hooks/agent-state.sh` script.
const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../claude-plugin/hooks/agent-state.sh"
);

/// The hook input of the Claude session `abc-123`.
const INPUT: &str = r#"{"session_id":"abc-123","hook_event_name":"X"}"#;

/// The state file of the Claude session `abc-123`, relative to the worktree.
const FILE: &str = ".jam-factory/agents/abc-123.json";

/// The hook input of the Claude session `abc-123` for the tool `name` with the tool use `id`.
fn tool_input(name: &str, id: &str) -> String {
    format!(
        r#"{{"session_id":"abc-123","hook_event_name":"X","tool_name":"{name}","tool_input":{{}},"tool_use_id":"{id}"}}"#
    )
}

/// A temp dir and the git repo in its subfolder `my repo`.
fn repo() -> (TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("my repo");

    fs::create_dir(&dir).unwrap();
    git(&dir, &["init", "-q"]);

    (tmp, dir)
}

/// Runs `git args` in `dir` without the user and system git config, and returns its stdout.
fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stderr(Stdio::null())
        .output()
        .unwrap();

    assert!(output.status.success(), "git {args:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// Runs `sh agent-state.sh arg` in `dir` with `stdin` as the hook input.
fn run(dir: &Path, arg: &str, stdin: &str) -> Output {
    let mut child = Command::new("sh")
        .arg(SCRIPT)
        .arg(arg)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CEILING_DIRECTORIES", std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();

    child.wait_with_output().unwrap()
}

/// The parsed state file of the Claude session `abc-123` in the worktree `dir`.
fn state_file(dir: &Path) -> Value {
    let text = fs::read_to_string(dir.join(FILE)).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// Whether `value` has the form `YYYY-MM-DDTHH:MM:SSZ`.
fn is_utc_time(value: &str) -> bool {
    let pattern = "dddd-dd-ddTdd:dd:ddZ";

    value.len() == pattern.len()
        && value.bytes().zip(pattern.bytes()).all(|(c, p)| match p {
            b'd' => c.is_ascii_digit(),
            _ => c == p,
        })
}

#[test]
fn each_state_writes_the_session_file() {
    let (_tmp, dir) = repo();

    for state in ["idle", "working", "blocked", "done"] {
        let output = run(&dir, state, INPUT);

        assert_eq!(output.status.code(), Some(0), "{state}");
        assert!(output.stdout.is_empty(), "{state}");

        let file = state_file(&dir);

        assert_eq!(file["state"], state);
        assert!(is_utc_time(file["started"].as_str().unwrap()), "{state}");
        assert!(is_utc_time(file["updated"].as_str().unwrap()), "{state}");
    }
}

#[test]
fn started_survives_later_writes() {
    let (_tmp, dir) = repo();
    run(&dir, "idle", INPUT);

    let mut file = state_file(&dir);
    file["started"] = "2020-01-01T00:00:00Z".into();
    fs::write(dir.join(FILE), file.to_string()).unwrap();

    run(&dir, "working", INPUT);

    let file = state_file(&dir);

    assert_eq!(file["state"], "working");
    assert_eq!(file["started"], "2020-01-01T00:00:00Z");
}

#[test]
fn later_writes_keep_the_same_file() {
    use std::os::unix::fs::MetadataExt;

    let (_tmp, dir) = repo();
    run(&dir, "idle", INPUT);

    let inode = fs::metadata(dir.join(FILE)).unwrap().ino();

    run(&dir, "working", INPUT);
    run(&dir, "tool", &tool_input("Bash", "toolu_1"));
    run(&dir, "done", INPUT);

    assert_eq!(fs::metadata(dir.join(FILE)).unwrap().ino(), inode);
    assert_eq!(state_file(&dir)["state"], "done");
}

#[test]
fn end_deletes_the_file() {
    let (_tmp, dir) = repo();
    run(&dir, "idle", INPUT);

    assert!(dir.join(FILE).exists());

    let output = run(&dir, "end", INPUT);

    assert_eq!(output.status.code(), Some(0));
    assert!(!dir.join(FILE).exists());
}

#[test]
fn the_folder_ignores_itself() {
    let (_tmp, dir) = repo();
    run(&dir, "idle", INPUT);

    assert_eq!(
        fs::read_to_string(dir.join(".jam-factory/.gitignore")).unwrap(),
        "*\n"
    );
    assert_eq!(git(&dir, &["status", "--porcelain"]), "");
}

#[test]
fn a_subfolder_writes_at_the_worktree_root() {
    let (_tmp, dir) = repo();
    let src = dir.join("src");
    fs::create_dir(&src).unwrap();

    run(&src, "idle", INPUT);

    assert!(dir.join(FILE).exists());
    assert!(!src.join(".jam-factory").exists());
}

#[test]
fn a_write_leaves_no_temp_file() {
    let (_tmp, dir) = repo();
    run(&dir, "idle", INPUT);
    run(&dir, "working", INPUT);

    let names: Vec<String> = fs::read_dir(dir.join(".jam-factory/agents"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();

    assert_eq!(names, ["abc-123.json"]);
}

#[test]
fn a_bad_session_id_writes_nothing() {
    let (_tmp, dir) = repo();

    for input in [r#"{"session_id":"../x"}"#, "{}"] {
        let output = run(&dir, "working", input);

        assert_eq!(output.status.code(), Some(0), "{input}");
    }

    assert!(!dir.join(".jam-factory").exists());
}

#[test]
fn a_nested_session_id_is_ignored() {
    let (_tmp, dir) = repo();
    let input = r#"{"session_id":"abc-123","cwd":"/x","hook_event_name":"PostToolUse","tool_name":"mcp__x","tool_input":{"session_id":"other-1"}}"#;

    run(&dir, "working", input);

    assert_eq!(state_file(&dir)["state"], "working");
    assert!(!dir.join(".jam-factory/agents/other-1.json").exists());
}

#[test]
fn a_tool_does_not_change_the_state() {
    let (_tmp, dir) = repo();
    run(&dir, "working", INPUT);
    run(&dir, "tool", &tool_input("Bash", "t1"));

    let file = state_file(&dir);

    assert_eq!(file["state"], "working");
    assert_eq!(file["tool"], "t1");
}

#[test]
fn a_blocked_state_survives_another_tool() {
    let (_tmp, dir) = repo();
    run(&dir, "working", INPUT);
    run(&dir, "tool", &tool_input("Bash", "t1"));
    run(&dir, "blocked", INPUT);
    run(&dir, "tool", &tool_input("Read", "t2"));
    run(&dir, "working", &tool_input("Read", "t2"));

    let file = state_file(&dir);

    assert_eq!(file["state"], "blocked");
    assert_eq!(file["tool"], "t1");
}

#[test]
fn the_blocked_tool_clears_blocked() {
    let (_tmp, dir) = repo();
    run(&dir, "working", INPUT);
    run(&dir, "tool", &tool_input("Bash", "t1"));
    run(&dir, "blocked", INPUT);
    run(&dir, "working", &tool_input("Bash", "t1"));

    assert_eq!(state_file(&dir)["state"], "working");
}

#[test]
fn stop_clears_blocked() {
    let (_tmp, dir) = repo();
    run(&dir, "working", INPUT);
    run(&dir, "tool", &tool_input("Bash", "t1"));
    run(&dir, "blocked", INPUT);
    run(&dir, "done", INPUT);

    let file = state_file(&dir);

    assert_eq!(file["state"], "done");
    assert_eq!(file.get("tool"), None);
}

#[test]
fn a_question_blocks_until_it_ends() {
    let (_tmp, dir) = repo();
    let question = tool_input("AskUserQuestion", "q1");

    run(&dir, "working", INPUT);
    run(&dir, "tool", &question);

    assert_eq!(state_file(&dir).get("tool"), None);

    run(&dir, "blocked", &question);
    run(&dir, "tool", &question);
    run(&dir, "working", &tool_input("Read", "t2"));

    let file = state_file(&dir);

    assert_eq!(file["state"], "blocked");
    assert_eq!(file["tool"], "q1");

    run(&dir, "working", &question);

    assert_eq!(state_file(&dir)["state"], "working");
}

#[test]
fn the_board_reads_a_state_with_a_tool() {
    let (_tmp, dir) = repo();
    run(&dir, "working", INPUT);
    run(&dir, "tool", &tool_input("Bash", "t1"));

    let worktree = dir.to_string_lossy().into_owned();

    assert_eq!(
        agent_states(std::slice::from_ref(&worktree)),
        HashMap::from([(worktree, vec![AgentState::Working])])
    );
}

#[test]
fn outside_git_does_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let output = run(tmp.path(), "idle", INPUT);

    assert_eq!(output.status.code(), Some(0));
    assert!(!tmp.path().join(".jam-factory").exists());
}
