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

//! Serves the MCP tools over streamable HTTP on `127.0.0.1`.

use std::io;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use jam_factory_store::Store;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use tokio::net::TcpListener;

use crate::tools::FactoryServer;

/// The path of the MCP endpoint.
const MCP_PATH: &str = "/mcp";

/// The loopback hosts that every request may name in its Host header.
const LOOPBACK_HOSTS: [&str; 2] = ["127.0.0.1", "localhost"];

/// The port a request's Host header must name, and the hosts it may name besides the loopback ones.
#[derive(Clone)]
struct Hosts {
    port: u16,
    allowed: Arc<[String]>,
}

/// Binds `127.0.0.1:{port}` and serves the MCP at `/mcp` until the server fails.
pub async fn serve(
    store: Store,
    home: PathBuf,
    port: u16,
    allowed_hosts: Vec<String>,
) -> io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;

    serve_on(listener, store, home, allowed_hosts).await
}

/// Serves the MCP at `/mcp` on `listener`, with a new `FactoryServer` per MCP session.
async fn serve_on(
    listener: TcpListener,
    store: Store,
    home: PathBuf,
    allowed_hosts: Vec<String>,
) -> io::Result<()> {
    let hosts = Hosts {
        port: listener.local_addr()?.port(),
        allowed: allowed_hosts.into(),
    };

    let config = StreamableHttpServerConfig::default()
        .with_allowed_hosts(authorities(hosts.port, &hosts.allowed));

    let service = StreamableHttpService::new(
        move || Ok(FactoryServer::new(store.clone(), home.clone())),
        Arc::new(LocalSessionManager::default()),
        config,
    );

    let router = Router::new()
        .route_service(MCP_PATH, service)
        .layer(middleware::from_fn_with_state(hosts, check_host));

    axum::serve(listener, router).await
}

/// Answers 403 to a request whose Host header `host_allowed` refuses.
async fn check_host(State(hosts): State<Hosts>, request: Request, next: Next) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok());

    if !host_allowed(host, hosts.port, &hosts.allowed) {
        return (
            StatusCode::FORBIDDEN,
            "Forbidden: Host header is not allowed",
        )
            .into_response();
    }

    next.run(request).await
}

/// Tells whether `host` is `127.0.0.1:{port}`, `localhost:{port}` or `{h}:{port}` for a host `h` in `allowed`.
fn host_allowed(host: Option<&str>, port: u16, allowed: &[String]) -> bool {
    let Some(host) = host else {
        return false;
    };

    authorities(port, allowed)
        .iter()
        .any(|authority| authority.eq_ignore_ascii_case(host))
}

/// The `{h}:{port}` authorities of the loopback hosts and of each host `h` in `allowed`.
fn authorities(port: u16, allowed: &[String]) -> Vec<String> {
    LOOPBACK_HOSTS
        .into_iter()
        .chain(allowed.iter().map(String::as_str))
        .map(|host| format!("{host}:{port}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;

    use super::*;

    const INITIALIZE: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#;
    const INITIALIZED: &str = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    const TOOLS_LIST: &str = r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#;

    /// The longest wait for the end of a response.
    const READ_TIMEOUT: Duration = Duration::from_secs(10);

    /// An MCP served on a free port over a temp factory.
    struct Served {
        port: u16,
        _home: tempfile::TempDir,
    }

    /// The status, the lowercased headers and the body of an HTTP response.
    struct Reply {
        status: u16,
        headers: Vec<(String, String)>,
        body: String,
    }

    impl Reply {
        fn header(&self, name: &str) -> Option<&str> {
            self.headers
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        }
    }

    /// Serves the MCP on a free port of `127.0.0.1`, with the extra hosts `allowed`.
    async fn start(allowed: &[&str]) -> Served {
        let home = tempfile::tempdir().unwrap();
        let store = Store::new(home.path().join("factory"));

        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let allowed = allowed.iter().map(|host| host.to_string()).collect();

        tokio::spawn(serve_on(
            listener,
            store,
            home.path().to_path_buf(),
            allowed,
        ));

        Served { port, _home: home }
    }

    /// Posts `body` to `/mcp` on `port`, with the Host header `host` and the MCP session `session` when given.
    async fn post(port: u16, host: Option<&str>, session: Option<&str>, body: &str) -> Reply {
        let mut request = String::from("POST /mcp HTTP/1.1\r\n");

        if let Some(host) = host {
            request.push_str(&format!("Host: {host}\r\n"));
        }

        if let Some(session) = session {
            request.push_str(&format!("Mcp-Session-Id: {session}\r\n"));
        }

        request.push_str("Content-Type: application/json\r\n");
        request.push_str("Accept: application/json, text/event-stream\r\n");
        request.push_str("Connection: close\r\n");
        request.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));

        tokio::task::spawn_blocking(move || exchange(port, &request))
            .await
            .unwrap()
    }

    /// Sends `request` to `127.0.0.1:{port}` and reads the response until the server closes the connection.
    fn exchange(port: u16, request: &str) -> Reply {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        stream.set_read_timeout(Some(READ_TIMEOUT)).unwrap();
        stream.write_all(request.as_bytes()).unwrap();

        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).unwrap();

        parse(&bytes)
    }

    /// Parses the HTTP response `bytes`, with its chunks joined.
    fn parse(bytes: &[u8]) -> Reply {
        let end = find(bytes, b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&bytes[..end]);
        let mut lines = head.lines();

        let status = lines.next().unwrap().split(' ').nth(1).unwrap();
        let status = status.parse().unwrap();

        let headers: Vec<(String, String)> = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(key, value)| (key.trim().to_lowercase(), value.trim().to_string()))
            .collect();

        let chunked = headers
            .iter()
            .any(|(key, value)| key == "transfer-encoding" && value.contains("chunked"));

        let body = &bytes[end + 4..];
        let body = if chunked {
            dechunk(body)
        } else {
            body.to_vec()
        };

        Reply {
            status,
            headers,
            body: String::from_utf8_lossy(&body).into_owned(),
        }
    }

    /// Joins the chunks of the chunked HTTP body `body`.
    fn dechunk(mut body: &[u8]) -> Vec<u8> {
        let mut joined = Vec::new();

        loop {
            let line_end = find(body, b"\r\n").unwrap();
            let size = std::str::from_utf8(&body[..line_end]).unwrap();
            let size = usize::from_str_radix(size.trim(), 16).unwrap();

            if size == 0 {
                return joined;
            }

            let start = line_end + 2;
            joined.extend_from_slice(&body[start..start + size]);
            body = &body[start + size + 2..];
        }
    }

    /// The offset of the first `needle` in `bytes`.
    fn find(bytes: &[u8], needle: &[u8]) -> Option<usize> {
        bytes
            .windows(needle.len())
            .position(|window| window == needle)
    }

    #[tokio::test]
    async fn initialize_with_a_loopback_host_succeeds() {
        let served = start(&[]).await;
        let port = served.port;

        for host in [format!("127.0.0.1:{port}"), format!("localhost:{port}")] {
            let reply = post(port, Some(&host), None, INITIALIZE).await;

            assert_eq!(reply.status, 200, "{host}: {}", reply.body);
            assert!(reply.body.contains(r#""serverInfo""#), "{}", reply.body);
        }
    }

    #[tokio::test]
    async fn an_unknown_host_is_403() {
        let served = start(&["host.lima.internal"]).await;
        let port = served.port;

        let reply = post(
            port,
            Some(&format!("evil.example:{port}")),
            None,
            INITIALIZE,
        )
        .await;
        assert_eq!(reply.status, 403, "{}", reply.body);

        let served = start(&[]).await;
        let port = served.port;

        let host = format!("host.lima.internal:{port}");
        let reply = post(port, Some(&host), None, INITIALIZE).await;
        assert_eq!(reply.status, 403, "{}", reply.body);
    }

    #[tokio::test]
    async fn an_allowed_host_succeeds() {
        let served = start(&["host.lima.internal"]).await;
        let port = served.port;

        let host = format!("host.lima.internal:{port}");
        let reply = post(port, Some(&host), None, INITIALIZE).await;

        assert_eq!(reply.status, 200, "{}", reply.body);
    }

    #[tokio::test]
    async fn the_right_host_with_a_wrong_port_is_403() {
        let served = start(&["host.lima.internal"]).await;
        let port = served.port;

        for host in [
            "127.0.0.1:1",
            "localhost:1",
            "host.lima.internal:1",
            "127.0.0.1",
            "localhost",
            "host.lima.internal",
        ] {
            let reply = post(port, Some(host), None, INITIALIZE).await;

            assert_eq!(reply.status, 403, "{host}: {}", reply.body);
        }
    }

    #[tokio::test]
    async fn a_missing_host_is_403() {
        let served = start(&["host.lima.internal"]).await;

        let reply = post(served.port, None, None, INITIALIZE).await;

        assert_eq!(reply.status, 403, "{}", reply.body);
    }

    #[tokio::test]
    async fn tools_list_names_append_code() {
        let served = start(&[]).await;
        let port = served.port;
        let host = format!("127.0.0.1:{port}");

        let reply = post(port, Some(&host), None, INITIALIZE).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        let session = reply.header("mcp-session-id").unwrap().to_string();

        let reply = post(port, Some(&host), Some(&session), INITIALIZED).await;
        assert_eq!(reply.status, 202, "{}", reply.body);

        let reply = post(port, Some(&host), Some(&session), TOOLS_LIST).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        assert!(
            reply.body.contains(r#""name":"append_code""#),
            "{}",
            reply.body
        );
    }

    #[test]
    fn host_allowed_rules() {
        let lima = vec!["host.lima.internal".to_string()];

        assert!(host_allowed(Some("127.0.0.1:8732"), 8732, &[]));
        assert!(host_allowed(Some("localhost:8732"), 8732, &[]));
        assert!(host_allowed(Some("LocalHost:8732"), 8732, &[]));
        assert!(host_allowed(Some("host.lima.internal:8732"), 8732, &lima));

        assert!(!host_allowed(None, 8732, &lima));
        assert!(!host_allowed(Some(""), 8732, &lima));
        assert!(!host_allowed(Some("127.0.0.1"), 8732, &lima));
        assert!(!host_allowed(Some("127.0.0.1:80"), 8732, &lima));
        assert!(!host_allowed(Some("[::1]:8732"), 8732, &lima));
        assert!(!host_allowed(Some("evil.example:8732"), 8732, &lima));
        assert!(!host_allowed(Some("host.lima.internal:8732"), 8732, &[]));
        assert!(!host_allowed(Some("host.lima.internal:8733"), 8732, &lima));
        assert!(!host_allowed(Some("host.lima.internal"), 8732, &lima));
    }
}
