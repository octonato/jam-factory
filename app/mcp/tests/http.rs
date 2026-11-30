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
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::TempDir;

const BINARY: &str = env!("CARGO_BIN_EXE_jam-factory-mcp");
const TIMEOUT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(10);

const INITIALIZE: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#;

/// A `jam-factory-mcp --http` child on a home folder, killed and reaped on drop.
struct Server {
    child: Child,
    _home: TempDir,
}

impl Server {
    /// Starts `jam-factory-mcp --http` with `config` as its `config.json`, with its stdin piped.
    fn start(config: Value) -> Server {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join(".jam-factory").join("config.json");

        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, config.to_string()).unwrap();

        let child = Command::new(BINARY)
            .arg("--http")
            .env("HOME", home.path())
            .env_remove("JAM_FACTORY_MCP_PORT")
            .stdin(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();

        Server { child, _home: home }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A free port on `127.0.0.1`.
fn free_port() -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();

    listener.local_addr().unwrap().port()
}

/// Whether something accepts connections on `127.0.0.1:{port}`.
fn listening(port: u16) -> bool {
    TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_ok()
}

/// Posts an MCP `initialize` request to `/mcp` on `127.0.0.1:{port}` with the Host header `host`, and returns the raw response.
fn initialize(port: u16, host: &str) -> String {
    let request = format!(
        "POST /mcp HTTP/1.1\r\n\
         Host: {host}\r\n\
         Content-Type: application/json\r\n\
         Accept: application/json, text/event-stream\r\n\
         Connection: close\r\n\
         Content-Length: {}\r\n\
         \r\n\
         {INITIALIZE}",
        INITIALIZE.len()
    );

    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    stream.set_read_timeout(Some(TIMEOUT)).unwrap();
    stream.write_all(request.as_bytes()).unwrap();

    let mut response = Vec::new();
    stream.read_to_end(&mut response).unwrap();

    String::from_utf8_lossy(&response).into_owned()
}

/// Polls `condition` for up to `TIMEOUT`, and returns whether it held.
fn eventually(mut condition: impl FnMut() -> bool) -> bool {
    let start = Instant::now();

    while !condition() {
        if start.elapsed() > TIMEOUT {
            return false;
        }

        thread::sleep(POLL);
    }

    true
}

#[test]
fn the_server_exits_when_its_stdin_closes() {
    let port = free_port();
    let mut server = Server::start(json!({ "mcpPort": port }));

    assert!(eventually(|| listening(port)), "the server did not listen");

    drop(server.child.stdin.take());

    let exited = eventually(|| server.child.try_wait().unwrap().is_some());

    assert!(exited, "the server did not exit");
    assert!(server.child.wait().unwrap().success());
    assert!(!listening(port));
}

#[test]
fn a_host_in_allowed_hosts_can_initialize() {
    let port = free_port();
    let _server = Server::start(json!({ "mcpPort": port, "allowedHosts": ["host.lima.internal"] }));

    assert!(eventually(|| listening(port)), "the server did not listen");

    let response = initialize(port, &format!("host.lima.internal:{port}"));

    assert!(response.starts_with("HTTP/1.1 200 "), "{response}");
}

#[test]
fn a_host_missing_from_allowed_hosts_is_403() {
    let port = free_port();
    let _server = Server::start(json!({ "mcpPort": port }));

    assert!(eventually(|| listening(port)), "the server did not listen");

    let response = initialize(port, &format!("host.lima.internal:{port}"));

    assert!(response.starts_with("HTTP/1.1 403 "), "{response}");
}
