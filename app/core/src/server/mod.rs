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

//! A local HTTP server for the factory store and the embedded dashboard.

pub mod api;
pub mod attention;
pub mod dashboard;
#[cfg(test)]
mod fake_store;
pub mod github;
pub mod http;
pub mod issues;
pub mod notes;
pub mod open;
pub mod pr_news;
pub mod pr_poll;
pub mod prs;
pub mod pty;
pub mod refresh;
pub mod repo_github;
pub mod repos;
#[cfg(target_os = "macos")]
mod spawn;
pub mod submit;
pub mod terminal;
pub mod terminals;
pub mod watch;
pub mod worktrees;

use std::io;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use dashboard::embedded;
use http::{ReadError, Request, Response, read_request};
use repos::RepoList;
use terminals::Terminals;
use watch::Watches;

use crate::store::Store;

const READ_TIMEOUT: Duration = Duration::from_secs(5);
const ACCEPT_BACKOFF: Duration = Duration::from_millis(10);

/// A server on `127.0.0.1` that runs until dropped. Dropping it kills its terminals.
pub struct Server {
    address: SocketAddr,
    stop: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
    terminals: Arc<Terminals>,
    watches: Arc<Watches>,
}

/// What a request can use: the store, the configured repos, the running terminals and the watches.
#[derive(Clone)]
struct Shared {
    store: Arc<dyn Store>,
    repos: Arc<dyn RepoList>,
    terminals: Arc<Terminals>,
    watches: Arc<Watches>,
}

impl Server {
    /// Serves `store` and `repos` on `127.0.0.1:port`, or on a free port if `port` is 0.
    pub fn start(store: Arc<dyn Store>, repos: Arc<dyn RepoList>, port: u16) -> io::Result<Server> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let terminals = Arc::new(Terminals::default());
        let watches = Arc::new(Watches::load(repos.watches_file()));

        prs::CACHE.set_news_file(repos.pr_news_file());

        let shared = Shared {
            store: Arc::clone(&store),
            repos: Arc::clone(&repos),
            terminals: Arc::clone(&terminals),
            watches: Arc::clone(&watches),
        };

        let accept = {
            let stop = Arc::clone(&stop);
            let port = address.port();
            thread::Builder::new()
                .name(format!("jam-board-server-{port}"))
                .spawn(move || accept_loop(listener, &shared, port, &stop))?
        };

        let server = Server {
            address,
            stop,
            accept: Some(accept),
            terminals,
            watches,
        };

        if repos.watches_file().is_some() {
            let watches = Arc::clone(&server.watches);
            let stop = Arc::clone(&server.stop);

            watch::start(watches, store, Arc::clone(&repos), stop)?;
        }

        if repos.pr_news_file().is_some() {
            let stop = Arc::clone(&server.stop);

            pr_poll::start(repos, stop)?;
        }

        Ok(server)
    }

    pub fn port(&self) -> u16 {
        self.address.port()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);

        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }

        self.terminals.kill_all();
    }
}

/// Answers one request with `store`, `repos`, `terminals` and `watches`, served on `port`.
pub fn handle(
    store: &dyn Store,
    repos: &dyn RepoList,
    terminals: &Terminals,
    watches: &Watches,
    port: u16,
    request: &Request,
) -> Response {
    if !local_host(request, port) {
        return Response::error(403);
    }

    match request.method.as_str() {
        "GET" if request.target.starts_with("/api/") => {
            api::get(store, repos, terminals, watches, &request.target)
        }
        "GET" => dashboard_file(&request.target),
        "POST" => api::post(store, repos, terminals, watches, request),
        "PUT" => api::put(store, request),
        _ => Response::error(405),
    }
}

/// Whether the `Host` header is `127.0.0.1:<port>` or `localhost:<port>`.
fn local_host(request: &Request, port: u16) -> bool {
    request.header("Host").is_some_and(|host| {
        host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}")
    })
}

/// The embedded dashboard file at the path in `target`, or `404`.
fn dashboard_file(target: &str) -> Response {
    let path = target.split(['?', '#']).next().unwrap_or_default();

    match embedded(path) {
        Some(file) => Response::new(200, file.content_type, file.bytes.to_vec()),
        None => Response::error(404),
    }
}

fn accept_loop(listener: TcpListener, shared: &Shared, port: u16, stop: &AtomicBool) {
    while !stop.load(Ordering::SeqCst) {
        let Ok((stream, _)) = listener.accept() else {
            thread::sleep(ACCEPT_BACKOFF);
            continue;
        };

        if stream.set_nonblocking(false).is_err() {
            continue;
        }

        let shared = shared.clone();
        let _ = thread::Builder::new().spawn(move || serve(&shared, port, stream));
    }
}

fn serve(shared: &Shared, port: u16, mut stream: TcpStream) {
    let store = shared.store.as_ref();
    let repos = shared.repos.as_ref();
    let terminals = shared.terminals.as_ref();
    let watches = shared.watches.as_ref();

    if stream.set_read_timeout(Some(READ_TIMEOUT)).is_err() {
        return;
    }

    let response = match read_request(&mut stream) {
        Ok(request) if local_host(&request, port) && terminal::is_upgrade(&request) => {
            if stream.set_read_timeout(None).is_ok() {
                terminal::serve(store, repos, terminals, &request, stream);
            }
            return;
        }
        Ok(request) => handle(store, repos, terminals, watches, port, &request),
        Err(ReadError::Status(status)) => Response::error(status),
        Err(ReadError::Closed) => return,
    };

    let _ = response.write_to(&mut stream);
}
