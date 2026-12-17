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

//! Serves the factory folder over MCP on stdio or, with `--http`, over HTTP, or exports a session with `export`.

mod access;
mod excerpt;
mod export;
mod http;
mod tools;

use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;

use jam_factory_store::{Store, root};
use rmcp::ServiceExt;
use rmcp::transport::stdio;
use tokio::sync::oneshot;

use crate::tools::FactoryServer;

const EXPORT: &str = "export";
const HTTP: &str = "--http";

#[tokio::main]
async fn main() -> ExitCode {
    let Some(home) = std::env::home_dir() else {
        eprintln!("Cannot find the home folder");
        return ExitCode::FAILURE;
    };

    let args: Vec<String> = std::env::args().skip(1).collect();

    if let Some((command, rest)) = args.split_first()
        && command == EXPORT
    {
        return run_export(rest, &home);
    }

    let root = match root::resolve(&home) {
        Ok(root) => root,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };

    let store = Store::new(root);

    if args.first().is_some_and(|arg| arg == HTTP) {
        return run_http(store, home).await;
    }

    migrate(&store);

    let server = FactoryServer::new(store, home);

    let service = match server.serve(stdio()).await {
        Ok(service) => service,
        Err(error) => {
            eprintln!("Cannot start the MCP server: {error}");
            return ExitCode::FAILURE;
        }
    };

    if let Err(error) = service.waiting().await {
        eprintln!("The MCP server stopped: {error}");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

/// Serves `store` over HTTP on the MCP port, for the hosts in `allowedHosts`, until the server fails or stdin closes.
async fn run_http(store: Store, home: PathBuf) -> ExitCode {
    let port = match root::resolve_mcp_port(&home) {
        Ok(port) => port,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };

    let allowed_hosts = match root::resolve_allowed_hosts(&home) {
        Ok(hosts) => hosts,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };

    migrate(&store);

    eprintln!("Serving MCP on http://127.0.0.1:{port}/mcp");

    tokio::select! {
        result = http::serve(store, home, port, allowed_hosts) => {
            if let Err(error) = result {
                eprintln!("Cannot serve MCP on 127.0.0.1:{port}: {error}");
                return ExitCode::FAILURE;
            }
        }

        () = stdin_closed() => {}
    }

    ExitCode::SUCCESS
}

/// Waits until stdin, read on its own thread, reaches its end or fails.
async fn stdin_closed() {
    let (closed, wait) = oneshot::channel();

    thread::spawn(move || {
        let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
        let _ = closed.send(());
    });

    let _ = wait.await;
}

/// Moves the old sessions of `store` to their current place, replaces `archived` with `finalized`, and prints each change or error.
fn migrate(store: &Store) {
    match store.migrate() {
        Ok(moved) => {
            for m in moved {
                eprintln!("Moved the session {} to {}", m.from, m.to);
            }
        }
        Err(error) => eprintln!("Cannot move the old sessions: {error}"),
    }

    match store.migrate_archived() {
        Ok(changed) => {
            for s in changed {
                eprintln!("Replaced archived with finalized in the session {s}");
            }
        }
        Err(error) => eprintln!("Cannot replace archived with finalized: {error}"),
    }
}

/// Runs `export` with `args` in the current folder, and prints its result or its error.
fn run_export(args: &[String], home: &Path) -> ExitCode {
    let result = std::env::current_dir()
        .map_err(|e| format!("Cannot read the current folder: {e}"))
        .and_then(|cwd| export::run(args, home, &cwd));

    match result {
        Ok(line) => {
            println!("{line}");
            ExitCode::SUCCESS
        }

        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
