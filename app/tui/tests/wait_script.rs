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

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use percent_encoding::percent_decode_str;
use serde_json::json;
use tempfile::TempDir;

/// The path of the `claude-plugin/skills/review/wait-for-push.sh` script.
const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../claude-plugin/skills/review/wait-for-push.sh"
);

/// The longest run of the script in a test.
const TIMEOUT: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(50);

const PR: &str = "12";

/// Commits that the worktree does not hold.
const NEW: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const IGNORED: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

/// The worktree `my w&t` with two commits, and an empty home folder.
struct Fixture {
    _tmp: TempDir,
    home: PathBuf,
    worktree: PathBuf,
    parent: String,
    reviewed: String,
}

impl Fixture {
    fn new() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let worktree = tmp.path().join("my w&t");

        fs::create_dir(&home).unwrap();
        fs::create_dir(&worktree).unwrap();
        git(&worktree, &["init", "-q"]);

        let parent = commit(&worktree, "one");
        let reviewed = commit(&worktree, "two");

        Fixture {
            _tmp: tmp,
            home,
            worktree,
            parent,
            reviewed,
        }
    }

    /// The script waiting for a push after the reviewed commit, with short waits, no port and no MCP URL.
    fn script(&self) -> Command {
        let mut command = Command::new(SCRIPT);

        command
            .arg(&self.worktree)
            .args([PR, &self.reviewed])
            .env("HOME", &self.home)
            .env("JAM_WAIT_INTERVAL", "1")
            .env("JAM_WAIT_LIMIT", "2")
            .env_remove("JAM_FACTORY_PORT")
            .env_remove("JAM_FACTORY_MCP_URL");

        command
    }

    /// The line the script prints against a server on `port`.
    fn wait(&self, port: u16) -> String {
        line(self.script().env("JAM_FACTORY_PORT", port.to_string()))
    }

    /// The line the script prints with the MCP URL `url` and the server port `port`.
    fn wait_with_url(&self, url: &str, port: u16) -> String {
        line(
            self.script()
                .env("JAM_FACTORY_MCP_URL", url)
                .env("JAM_FACTORY_PORT", port.to_string()),
        )
    }
}

/// A server on a free port that answers each connection with the next canned reply, and repeats the last one.
struct Stub {
    port: u16,
    requests: Receiver<String>,
}

impl Stub {
    /// Serves `replies` and records the request line of each request.
    fn serve(replies: Vec<String>) -> Stub {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (sender, requests) = mpsc::channel();

        thread::spawn(move || {
            let last = replies.last().cloned();
            let replies = replies.into_iter().chain(last.into_iter().cycle());

            for reply in replies {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = sender.send(read_request_line(&stream));
                let _ = stream.write_all(reply.as_bytes());
            }
        });

        Stub { port, requests }
    }

    /// The target of the next request this server received.
    fn target(&self) -> String {
        let line = self.requests.recv_timeout(TIMEOUT).unwrap();

        line.split(' ').nth(1).unwrap().to_string()
    }
}

/// The request line of the request on `stream`, after reading its headers.
fn read_request_line(stream: &TcpStream) -> String {
    let mut lines = BufReader::new(stream).lines().map_while(Result::ok);
    let first = lines.next().unwrap_or_default();

    lines.find(|line| line.is_empty());

    first
}

/// An HTTP reply with `status` and `body`.
fn reply(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// The reply for a watch of an open PR with the head `head`.
fn open(head: &str) -> String {
    reply(
        "200 OK",
        &json!({ "head": head, "ended": false }).to_string(),
    )
}

/// The percent-decoded value of the field `name` in the query of `target`.
fn query_field(target: &str, name: &str) -> Option<String> {
    let (_, query) = target.split_once('?')?;

    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == name)
        .and_then(|(_, value)| percent_decode_str(value).decode_utf8().ok())
        .map(|value| value.into_owned())
}

/// A free port on `127.0.0.1`.
fn free_port() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();

    listener.local_addr().unwrap().port()
}

/// The trimmed stdout of `git args` in `dir`, without the user and system git config.
fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .unwrap();

    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

/// Commits a new file named `name` in `dir`, and gives the full sha.
fn commit(dir: &Path, name: &str) -> String {
    fs::write(dir.join(name), name).unwrap();
    git(dir, &["add", name]);
    git(dir, &["commit", "-q", "-m", name]);

    git(dir, &["rev-parse", "HEAD"])
}

/// Runs `command`, and fails when it takes longer than `TIMEOUT`.
fn run(command: &mut Command) -> Output {
    let start = Instant::now();

    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > TIMEOUT {
            child.kill().unwrap();
            panic!("the script did not exit");
        }

        thread::sleep(POLL);
    }

    child.wait_with_output().unwrap()
}

/// The only line on the stdout of `command`, which succeeds.
fn line(command: &mut Command) -> String {
    let output = run(command);
    assert!(output.status.success(), "{output:?}");

    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1, "{stdout}");

    stdout.trim_end().to_string()
}

#[test]
fn a_new_head_is_a_push() {
    let f = Fixture::new();
    let stub = Stub::serve(vec![open(&f.reviewed), open(NEW)]);

    assert_eq!(f.wait(stub.port), format!("pushed {NEW}"));

    let target = stub.target();
    assert!(target.starts_with("/api/watch?"), "{target}");
    assert_eq!(
        query_field(&target, "path"),
        Some(f.worktree.display().to_string()),
        "{target}"
    );
    assert_eq!(query_field(&target, "number"), Some(PR.to_string()));
}

#[test]
fn an_older_head_is_not_a_push() {
    let f = Fixture::new();
    let ended = json!({ "head": f.parent, "ended": true }).to_string();
    let stub = Stub::serve(vec![open(&f.parent), reply("200 OK", &ended)]);

    assert_eq!(f.wait(stub.port), "ended");
}

#[test]
fn the_ignored_head_is_not_a_push() {
    let f = Fixture::new();
    let stub = Stub::serve(vec![open(IGNORED), open(NEW)]);

    let mut script = f.script();
    script
        .arg(IGNORED)
        .env("JAM_FACTORY_PORT", stub.port.to_string());

    assert_eq!(line(&mut script), format!("pushed {NEW}"));
}

#[test]
fn a_null_head_keeps_waiting() {
    let f = Fixture::new();
    let stub = Stub::serve(vec![
        reply("200 OK", r#"{"head":null,"ended":false}"#),
        reply(
            "200 OK",
            &format!(r#"{{ "head": "{NEW}", "ended": false }}"#),
        ),
    ]);

    assert_eq!(f.wait(stub.port), format!("pushed {NEW}"));
}

#[test]
fn a_short_failure_does_not_end_the_wait() {
    let f = Fixture::new();
    let stub = Stub::serve(vec![reply("500 Internal Server Error", ""), open(NEW)]);

    assert_eq!(f.wait(stub.port), format!("pushed {NEW}"));
}

#[test]
fn a_missing_watch_is_unavailable() {
    let f = Fixture::new();
    let stub = Stub::serve(vec![reply("404 Not Found", "")]);

    assert_eq!(
        f.wait(stub.port),
        "unavailable the board has no watch for PR 12"
    );
}

#[test]
fn a_closed_port_is_unavailable() {
    let f = Fixture::new();
    let port = free_port();

    assert_eq!(
        f.wait(port),
        format!("unavailable jam-factory-server does not answer on 127.0.0.1:{port}")
    );
}

#[test]
fn the_host_comes_from_the_mcp_url() {
    let f = Fixture::new();
    let stub = Stub::serve(vec![open(NEW)]);

    assert_eq!(
        f.wait_with_url("http://localhost:1/mcp", stub.port),
        format!("pushed {NEW}")
    );

    let port = free_port();

    assert_eq!(
        f.wait_with_url("http://jam.invalid:1/mcp", port),
        format!("unavailable jam-factory-server does not answer on jam.invalid:{port}")
    );
}

#[test]
fn a_url_without_a_host_name_means_the_loopback_host() {
    let f = Fixture::new();
    let port = free_port();

    for url in ["", "http://:1/mcp", "http://localhost/mcp"] {
        assert_eq!(
            f.wait_with_url(url, port),
            format!("unavailable jam-factory-server does not answer on 127.0.0.1:{port}"),
            "{url}"
        );
    }
}

#[test]
fn a_refused_host_names_the_setting() {
    let f = Fixture::new();
    let stub = Stub::serve(vec![reply("403 Forbidden", "")]);

    assert_eq!(
        f.wait(stub.port),
        "unavailable the server refuses the host 127.0.0.1: add it to allowedHosts and restart jam-factory-server"
    );
}

#[test]
fn the_port_comes_from_the_config() {
    let f = Fixture::new();
    let stub = Stub::serve(vec![open(NEW)]);

    let config = json!({ "mcpPort": free_port(), "port": stub.port, "root": "~/factory" });
    let dir = f.home.join(".jam-factory");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("config.json"), config.to_string()).unwrap();

    assert_eq!(line(&mut f.script()), format!("pushed {NEW}"));
}

#[test]
fn wrong_arguments_print_the_usage() {
    let f = Fixture::new();
    let mut script = f.script();

    let output = run(script.args([IGNORED, "extra"]));

    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .starts_with("usage: wait-for-push.sh")
    );
}
