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

//! A store that calls the tools of a `jam-factory-mcp` child process, and a `jam-factory-mcp --http` child.

use std::env;
use std::ffi::OsStr;
use std::net::{Ipv4Addr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{self, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use jam_factory_store::{FileRead, SessionEntry, SessionRef, StoreError};
use rmcp::model::{CallToolRequestParams, CallToolResult, ContentBlock};
use rmcp::service::{RunningService, ServiceError};
use rmcp::transport::TokioChildProcess;
use rmcp::{RoleClient, ServiceExt};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use tokio::io::{self, AsyncReadExt};
use tokio::process::{ChildStderr, Command};
use tokio::runtime::Runtime;
use tokio::time::timeout;

use crate::store::Store;

type Client = RunningService<RoleClient, ()>;

pub const MCP_BINARY: &str = "jam-factory-mcp";

/// The flag that makes `jam-factory-mcp` serve over HTTP.
const HTTP_FLAG: &str = "--http";

/// The longest wait for the stderr of a server child that failed to start.
const STDERR_TIMEOUT: Duration = Duration::from_secs(2);

/// The longest wait for the HTTP child to accept connections on its port.
const LISTEN_TIMEOUT: Duration = Duration::from_secs(5);

/// The pause between two checks of a starting HTTP child.
const LISTEN_POLL: Duration = Duration::from_millis(20);

/// A server child and the MCP client on its stdio.
struct Child {
    client: Arc<Client>,
    pid: Option<u32>,
}

/// A store backed by a `jam-factory-mcp` child, respawned once when a call finds it dead.
pub struct McpStore {
    program: PathBuf,
    home: Option<PathBuf>,
    runtime: Runtime,
    child: Mutex<Child>,
}

impl McpStore {
    /// Spawns `program` and connects to it.
    pub fn spawn(program: PathBuf) -> Result<McpStore, String> {
        McpStore::spawn_with_home(program, None)
    }

    /// Spawns `program`, with `HOME` set to `home` when given, and connects to it.
    fn spawn_with_home(program: PathBuf, home: Option<PathBuf>) -> Result<McpStore, String> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("jam-board-mcp")
            .enable_all()
            .build()
            .map_err(|e| format!("Cannot start the MCP client: {e}"))?;

        let child = runtime.block_on(connect(&program, home.as_deref()))?;

        Ok(McpStore {
            program,
            home,
            runtime,
            child: Mutex::new(child),
        })
    }

    /// The process id of the current server child.
    pub fn pid(&self) -> Option<u32> {
        self.child().pid
    }

    fn child(&self) -> MutexGuard<'_, Child> {
        self.child.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Calls the tool `name` with `arguments`, and retries once on a new child when the transport fails.
    fn call(&self, name: &'static str, arguments: Map<String, Value>) -> Result<Value, StoreError> {
        let client = Arc::clone(&self.child().client);

        let result = match self.call_on(&client, name, arguments.clone()) {
            Err(error) if transport_failed(&error) => {
                let client = self.respawn(&client)?;
                self.call_on(&client, name, arguments)
            }
            result => result,
        };

        let result = result.map_err(|e| StoreError::Io(format!("The {name} call failed: {e}")))?;

        reply(result)
    }

    fn call_on(
        &self,
        client: &Client,
        name: &'static str,
        arguments: Map<String, Value>,
    ) -> Result<CallToolResult, ServiceError> {
        let params = CallToolRequestParams::new(name).with_arguments(arguments);

        self.runtime.block_on(client.call_tool(params))
    }

    /// Replaces the child of the failed client `dead`, unless another call already did.
    fn respawn(&self, dead: &Arc<Client>) -> Result<Arc<Client>, StoreError> {
        let mut child = self.child();

        if Arc::ptr_eq(&child.client, dead) {
            let connected = connect(&self.program, self.home.as_deref());
            *child = self.runtime.block_on(connected).map_err(StoreError::Io)?;
        }

        Ok(Arc::clone(&child.client))
    }
}

impl Drop for McpStore {
    fn drop(&mut self) {
        let child = self.child.get_mut().unwrap_or_else(PoisonError::into_inner);

        if let Some(client) = Arc::get_mut(&mut child.client) {
            let _ = self.runtime.block_on(client.close());
        }
    }
}

impl Store for McpStore {
    fn list_sessions(&self) -> Result<Vec<SessionEntry>, StoreError> {
        let mut reply = self.call("list_sessions", Map::new())?;

        field(&mut reply, "sessions")
    }

    fn list_sessions_including_archived(&self) -> Result<Vec<SessionEntry>, StoreError> {
        let mut arguments = Map::new();
        arguments.insert("include_archived".to_string(), Value::Bool(true));
        let mut reply = self.call("list_sessions", arguments)?;

        field(&mut reply, "sessions")
    }

    fn list_files(&self, s: &SessionRef) -> Result<Vec<String>, StoreError> {
        let mut reply = self.call("list_files", session_args(s))?;

        field(&mut reply, "files")
    }

    fn read_file(&self, s: &SessionRef, path: &str) -> Result<FileRead, StoreError> {
        let mut arguments = session_args(s);
        arguments.insert("path".to_string(), Value::from(path));

        let mut reply = self.call("read_file", arguments)?;

        Ok(FileRead {
            content: field(&mut reply, "content")?,
            version: field(&mut reply, "version")?,
        })
    }

    fn write_file(
        &self,
        s: &SessionRef,
        path: &str,
        content: &str,
        expected_version: &str,
    ) -> Result<String, StoreError> {
        let mut arguments = session_args(s);
        arguments.insert("path".to_string(), Value::from(path));
        arguments.insert("content".to_string(), Value::from(content));
        arguments.insert(
            "expected_version".to_string(),
            Value::from(expected_version),
        );

        let mut reply = self.call("write_file", arguments)?;

        field(&mut reply, "version")
    }

    fn create_file(&self, s: &SessionRef, path: &str, content: &str) -> Result<String, StoreError> {
        let mut arguments = session_args(s);
        arguments.insert("path".to_string(), Value::from(path));
        arguments.insert("content".to_string(), Value::from(content));

        let mut reply = self.call("write_file", arguments)?;

        field(&mut reply, "version")
    }

    fn archive_session(&self, s: &SessionRef) -> Result<(), StoreError> {
        self.call("archive_session", session_args(s))?;

        Ok(())
    }
}

/// A `jam-factory-mcp --http` child that exits when its stdin closes, killed and reaped on drop.
pub struct McpHttpChild {
    child: process::Child,

    /// The child's stdin, open while this value lives.
    _stdin: process::ChildStdin,
}

impl McpHttpChild {
    /// Runs `{program} --http` with a stdin pipe and the board's stderr, and waits until it listens on `port`.
    pub fn spawn(program: &Path, port: u16) -> Result<McpHttpChild, String> {
        McpHttpChild::spawn_with_home(program, port, None)
    }

    /// Runs `{program} --http` like `spawn`, with `HOME` set to `home` when given.
    fn spawn_with_home(
        program: &Path,
        port: u16,
        home: Option<&Path>,
    ) -> Result<McpHttpChild, String> {
        let mut command = process::Command::new(program);
        command
            .arg(HTTP_FLAG)
            .stdin(Stdio::piped())
            .stderr(Stdio::inherit());

        if let Some(home) = home {
            command.env("HOME", home);
        }

        let mut child = command
            .spawn()
            .map_err(|e| format!("Cannot start {} {HTTP_FLAG}: {e}", program.display()))?;

        let stdin = child.stdin.take().expect("the child's stdin is piped");

        let mut child = McpHttpChild {
            child,
            _stdin: stdin,
        };

        child.wait_until_listening(program, port)?;

        Ok(child)
    }

    /// Waits until `127.0.0.1:{port}` accepts a connection, and fails when the child exits or `LISTEN_TIMEOUT` passes.
    fn wait_until_listening(&mut self, program: &Path, port: u16) -> Result<(), String> {
        let start = Instant::now();

        loop {
            let exited = self
                .child
                .try_wait()
                .map_err(|e| format!("Cannot check {} {HTTP_FLAG}: {e}", program.display()))?;

            if let Some(status) = exited {
                return Err(format!(
                    "{} {HTTP_FLAG} exited with {status}",
                    program.display()
                ));
            }

            if TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_ok() {
                return Ok(());
            }

            if start.elapsed() > LISTEN_TIMEOUT {
                return Err(format!(
                    "{} {HTTP_FLAG} did not listen on 127.0.0.1:{port} within {} seconds",
                    program.display(),
                    LISTEN_TIMEOUT.as_secs()
                ));
            }

            thread::sleep(LISTEN_POLL);
        }
    }

    /// Blocks until the child exits, and returns its status.
    pub fn wait(&mut self) -> std::io::Result<ExitStatus> {
        self.child.wait()
    }
}

impl Drop for McpHttpChild {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Finds `jam-factory-mcp` in `{home}/.local/bin`, else in the first folder of `path_var` that has it.
pub fn find_mcp_binary(home: &Path, path_var: Option<&OsStr>) -> Option<PathBuf> {
    let local = home.join(".local").join("bin").join(MCP_BINARY);
    if local.is_file() {
        return Some(local);
    }

    env::split_paths(path_var?)
        .map(|dir| dir.join(MCP_BINARY))
        .find(|candidate| candidate.is_file())
}

/// Spawns `program`, with `HOME` set to `home` when given, and initializes an MCP client on its stdio.
async fn connect(program: &Path, home: Option<&Path>) -> Result<Child, String> {
    let mut command = Command::new(program);
    command.kill_on_drop(true);

    if let Some(home) = home {
        command.env("HOME", home);
    }

    let (transport, stderr) = TokioChildProcess::builder(command)
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Cannot start {}: {e}", program.display()))?;
    let pid = transport.id();

    let client = match ().serve(transport).await {
        Ok(client) => client,
        Err(e) => {
            let error = format!("Cannot connect to {}: {e}", program.display());
            let reason = read_stderr(stderr).await;

            return Err(if reason.is_empty() {
                error
            } else {
                format!("{error}\n\n{reason}")
            });
        }
    };

    if let Some(stderr) = stderr {
        tokio::spawn(forward_stderr(stderr));
    }

    Ok(Child {
        client: Arc::new(client),
        pid,
    })
}

/// The trimmed text a stopped server child wrote on `stderr`.
async fn read_stderr(stderr: Option<ChildStderr>) -> String {
    let mut bytes = Vec::new();

    if let Some(mut stderr) = stderr {
        let _ = timeout(STDERR_TIMEOUT, stderr.read_to_end(&mut bytes)).await;
    }

    String::from_utf8_lossy(&bytes).trim().to_string()
}

/// Copies the stderr of a running server child to the board's stderr.
async fn forward_stderr(mut stderr: ChildStderr) {
    let _ = io::copy(&mut stderr, &mut io::stderr()).await;
}

/// Whether `error` means the child is gone.
fn transport_failed(error: &ServiceError) -> bool {
    matches!(
        error,
        ServiceError::TransportClosed | ServiceError::TransportSend(_)
    )
}

/// The `org`, `repo`, `branch` and `session` arguments that name `s`.
fn session_args(s: &SessionRef) -> Map<String, Value> {
    [
        ("org", s.org()),
        ("repo", s.repo()),
        ("branch", s.branch()),
        ("session", s.session()),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_string(), Value::from(value)))
    .collect()
}

/// The JSON reply of `result`, or the store error it holds.
fn reply(result: CallToolResult) -> Result<Value, StoreError> {
    let text = result
        .content
        .first()
        .and_then(ContentBlock::as_text)
        .map(|content| content.text.as_str())
        .unwrap_or_default();

    let failed = result.is_error == Some(true);

    match serde_json::from_str::<Value>(text) {
        Ok(value) if !failed => Ok(value),
        Ok(error) => Err(store_error(&error)),
        Err(_) if failed => Err(StoreError::Io(text.to_string())),
        Err(e) => Err(StoreError::Io(format!("The reply is not JSON: {e}"))),
    }
}

/// The store error that the JSON error reply `error` names.
fn store_error(error: &Value) -> StoreError {
    let code = error["code"].as_str().unwrap_or_default();
    let message = error["message"].as_str().unwrap_or_default();
    let current = error["current_version"].as_str().map(str::to_string);

    StoreError::from_code(code, message, current)
}

/// Takes the field `name` out of `reply` and decodes it.
fn field<T: DeserializeOwned>(reply: &mut Value, name: &str) -> Result<T, StoreError> {
    let value = reply.get_mut(name).map(Value::take).unwrap_or_default();

    serde_json::from_value(value)
        .map_err(|e| StoreError::Io(format!("The reply has no valid {name:?}: {e}")))
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs;
    use std::net::{Ipv4Addr, TcpListener, TcpStream};
    use std::process::Command;
    use std::thread;
    use std::time::{Duration, Instant};

    use jam_factory_store::root;
    use serde_json::json;

    use super::*;

    const DEATH_TIMEOUT: Duration = Duration::from_secs(10);

    /// A port that no process can listen on.
    const NO_LISTENER_PORT: u16 = 0;

    /// The `jam-factory-mcp` binary of the workspace debug build, if it is built.
    fn server_binary() -> Option<PathBuf> {
        let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/debug/jam-factory-mcp");

        binary.is_file().then_some(binary)
    }

    /// A free port on `127.0.0.1`.
    fn free_port() -> u16 {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();

        listener.local_addr().unwrap().port()
    }

    /// A temp home folder whose config file is `config`.
    fn home_with_config(config: &str) -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        let config_dir = home.path().join(root::CONFIG_DIR);

        fs::create_dir_all(&config_dir).unwrap();
        fs::write(config_dir.join(root::CONFIG_FILE), config).unwrap();

        home
    }

    /// A temp folder holding `server`, a script that logs each start to the file `$starts` and runs `body`.
    struct FakeServer {
        dir: tempfile::TempDir,
    }

    impl FakeServer {
        fn new(body: &str) -> FakeServer {
            use std::os::unix::fs::PermissionsExt;

            let dir = tempfile::tempdir().unwrap();
            let starts = dir.path().join("starts");
            let script = format!(
                "#!/bin/sh\nstarts='{}'\necho start >> \"$starts\"\n{body}",
                starts.display()
            );

            let server = dir.path().join("server");
            fs::write(&server, script).unwrap();
            fs::set_permissions(&server, fs::Permissions::from_mode(0o755)).unwrap();

            FakeServer { dir }
        }

        fn program(&self) -> PathBuf {
            self.dir.path().join("server")
        }

        fn starts(&self) -> usize {
            fs::read_to_string(self.dir.path().join("starts"))
                .unwrap_or_default()
                .lines()
                .count()
        }

        fn spawn(&self) -> McpStore {
            let home = self.dir.path().join("home");
            McpStore::spawn_with_home(self.program(), Some(home)).unwrap()
        }
    }

    /// Kills the child of `store` and waits until its client sees it gone.
    fn kill_child(store: &McpStore) {
        let pid = store.pid().unwrap().to_string();
        let killed = Command::new("kill").args(["-9", &pid]).status().unwrap();
        assert!(killed.success());

        let client = Arc::clone(&store.child().client);
        let start = Instant::now();

        while !client.is_transport_closed() {
            assert!(start.elapsed() < DEATH_TIMEOUT, "the child did not die");
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn text_result(text: &str, is_error: bool) -> CallToolResult {
        let content = vec![ContentBlock::text(text.to_string())];

        if is_error {
            CallToolResult::error(content)
        } else {
            CallToolResult::success(content)
        }
    }

    fn binary_in(dir: &Path) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let binary = dir.join(MCP_BINARY);
        fs::write(&binary, "").unwrap();
        binary
    }

    fn path_var(dirs: &[&Path]) -> OsString {
        env::join_paths(dirs).unwrap()
    }

    #[test]
    fn prefers_local_bin() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let local = binary_in(&home.join(".local").join("bin"));
        let on_path = dir.path().join("bin");
        binary_in(&on_path);

        let found = find_mcp_binary(&home, Some(&path_var(&[&on_path])));

        assert_eq!(found, Some(local));
    }

    #[test]
    fn falls_back_to_path() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let empty = dir.path().join("empty");
        fs::create_dir_all(&empty).unwrap();
        let first = dir.path().join("first");
        let expected = binary_in(&first);
        let second = dir.path().join("second");
        binary_in(&second);

        let found = find_mcp_binary(&home, Some(&path_var(&[&empty, &first, &second])));

        assert_eq!(found, Some(expected));
    }

    #[test]
    fn none_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let empty = dir.path().join("empty");
        fs::create_dir_all(&empty).unwrap();
        fs::create_dir_all(home.join(".local").join("bin").join(MCP_BINARY)).unwrap();

        assert_eq!(find_mcp_binary(&home, Some(&path_var(&[&empty]))), None);
        assert_eq!(find_mcp_binary(&home, None), None);
    }

    #[test]
    fn watch_enumeration_includes_archives_without_changing_normal_session_listing() {
        let Some(binary) = server_binary() else {
            eprintln!("skipped: jam-factory-mcp is not built");
            return;
        };
        let home = tempfile::tempdir().unwrap();
        let session = home
            .path()
            .join(root::CONFIG_DIR)
            .join(root::DEFAULT_ROOT)
            .join("o/r/sessions/feature/session-20261206-1554-11ac6c4");
        fs::create_dir_all(&session).unwrap();
        fs::write(
            session.join("session.json"),
            json!({"flow":"review","pr":12,"archived":true}).to_string(),
        )
        .unwrap();
        let store = McpStore::spawn_with_home(binary, Some(home.path().to_path_buf())).unwrap();

        assert!(store.list_sessions().unwrap().is_empty());
        let all = store.list_sessions_including_archived().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].data.as_ref().unwrap()["archived"], true);
        assert!(store.list_sessions().unwrap().is_empty());
    }

    #[test]
    fn mcp_store_respawns_once() {
        let Some(binary) = server_binary() else {
            eprintln!("skipped: jam-factory-mcp is not built");
            return;
        };

        let server = FakeServer::new(&format!("exec '{}'\n", binary.display()));
        let store = server.spawn();
        let first = store.pid();

        kill_child(&store);

        assert_eq!(store.list_sessions(), Ok(Vec::new()));
        assert_ne!(store.pid(), first);
        assert_eq!(server.starts(), 2);
    }

    #[test]
    fn a_failed_respawn_is_an_error() {
        let Some(binary) = server_binary() else {
            eprintln!("skipped: jam-factory-mcp is not built");
            return;
        };

        let body = format!(
            "if [ \"$(wc -l < \"$starts\")\" -gt 1 ]; then exit 1; fi\nexec '{}'\n",
            binary.display()
        );
        let server = FakeServer::new(&body);
        let store = server.spawn();

        kill_child(&store);

        let error = store.list_sessions().unwrap_err();

        assert_eq!(error.code(), "io");
        assert_eq!(server.starts(), 2);
    }

    #[test]
    fn missing_program_fails_to_spawn() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("jam-factory-mcp");

        let error = McpStore::spawn(program.clone()).err().unwrap();

        assert!(error.contains(&program.display().to_string()), "{error}");
    }

    #[test]
    fn a_bad_config_error_holds_the_server_reason() {
        let Some(binary) = server_binary() else {
            eprintln!("skipped: jam-factory-mcp is not built");
            return;
        };

        let home = tempfile::tempdir().unwrap();
        let config_dir = home.path().join(root::CONFIG_DIR);
        fs::create_dir_all(&config_dir).unwrap();
        fs::write(config_dir.join(root::CONFIG_FILE), r#"{ "root": 3 }"#).unwrap();

        let reason = root::resolve(home.path()).unwrap_err().to_string();
        let error = McpStore::spawn_with_home(binary, Some(home.path().to_path_buf()))
            .err()
            .unwrap();

        assert!(error.contains(&reason), "{error}");
    }

    #[test]
    fn the_http_child_serves_and_dies_on_drop() {
        let Some(binary) = server_binary() else {
            eprintln!("skipped: jam-factory-mcp is not built");
            return;
        };

        let port = free_port();
        let home = home_with_config(&format!(r#"{{ "mcpPort": {port} }}"#));

        let child = McpHttpChild::spawn_with_home(&binary, port, Some(home.path())).unwrap();

        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_ok());

        drop(child);

        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());
    }

    #[test]
    fn an_http_child_that_exits_at_once_fails_to_spawn() {
        let Some(binary) = server_binary() else {
            eprintln!("skipped: jam-factory-mcp is not built");
            return;
        };

        let port = free_port();
        let home = home_with_config(&format!(
            r#"{{ "mcpPort": {port}, "allowedHosts": ["a:1"] }}"#
        ));

        let error = McpHttpChild::spawn_with_home(&binary, port, Some(home.path()))
            .err()
            .unwrap();

        assert!(error.contains(&binary.display().to_string()), "{error}");
        assert!(error.contains("exited"), "{error}");
    }

    #[test]
    fn an_http_child_that_never_listens_fails_to_spawn() {
        let server = FakeServer::new("exec cat\n");

        let error = McpHttpChild::spawn(&server.program(), NO_LISTENER_PORT)
            .err()
            .unwrap();

        assert!(error.contains("did not listen"), "{error}");
        assert!(
            error.contains(&format!("127.0.0.1:{NO_LISTENER_PORT}")),
            "{error}"
        );
    }

    #[test]
    fn wait_returns_when_the_http_child_dies() {
        let Some(binary) = server_binary() else {
            eprintln!("skipped: jam-factory-mcp is not built");
            return;
        };

        let port = free_port();
        let home = home_with_config(&format!(r#"{{ "mcpPort": {port} }}"#));

        let mut child = McpHttpChild::spawn_with_home(&binary, port, Some(home.path())).unwrap();
        let pid = child.child.id().to_string();

        let killed = Command::new("kill").args(["-9", &pid]).status().unwrap();
        assert!(killed.success());

        let status = child.wait().unwrap();

        assert!(!status.success());
    }

    #[test]
    fn tool_errors_map_to_their_store_error() {
        let conflict = json!({ "code": "conflict", "message": "stale", "current_version": "abc" });
        let not_found = json!({ "code": "not_found", "message": "gone", "current_version": null });

        assert_eq!(
            reply(text_result(&conflict.to_string(), true)),
            Err(StoreError::Conflict {
                current: "abc".to_string()
            })
        );
        assert_eq!(
            reply(text_result(&not_found.to_string(), true)),
            Err(StoreError::NotFound("gone".to_string()))
        );
        assert_eq!(
            reply(text_result("bad arguments", true)),
            Err(StoreError::Io("bad arguments".to_string()))
        );
        assert_eq!(
            reply(text_result(r#"{"files":[]}"#, false)),
            Ok(json!({ "files": [] }))
        );
    }
}
