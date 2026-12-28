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

//! Serves the board on the port in `JAM_FACTORY_PORT` or `~/.jam-factory/config.json` until killed or until the HTTP MCP exits.

use std::env;
use std::process::ExitCode;
use std::sync::Arc;

use jam_board_core::mcp_client::{MCP_BINARY, McpHttpChild, McpStore, find_mcp_binary};
use jam_board_core::server::Server;
use jam_board_core::server::repos::ConfigRepos;
use jam_factory_store::root::{resolve_allowed_hosts, resolve_mcp_port, resolve_port};

fn main() -> ExitCode {
    let Some(home) = env::home_dir() else {
        eprintln!("Cannot find the home folder");
        return ExitCode::FAILURE;
    };

    let port = match resolve_port(&home) {
        Ok(port) => port,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };

    let mcp_port = match resolve_mcp_port(&home) {
        Ok(port) => port,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };

    let allowed_hosts = match resolve_allowed_hosts(&home) {
        Ok(hosts) => hosts,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };

    let Some(program) = find_mcp_binary(&home, env::var_os("PATH").as_deref()) else {
        eprintln!(
            "Cannot find {MCP_BINARY} in ~/.local/bin or on PATH. Run `just install` in app/."
        );
        return ExitCode::FAILURE;
    };

    let store = match McpStore::spawn(program.clone()) {
        Ok(store) => store,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };

    let mut mcp_http = match McpHttpChild::spawn(&program, mcp_port) {
        Ok(child) => child,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };

    let repos = Arc::new(ConfigRepos { home });

    let server = match Server::start(Arc::new(store), repos, port, allowed_hosts) {
        Ok(server) => server,
        Err(error) => {
            eprintln!("Cannot listen on 127.0.0.1:{port}: {error}");
            return ExitCode::FAILURE;
        }
    };

    eprintln!("Serving on http://127.0.0.1:{}", server.port());

    match mcp_http.wait() {
        Ok(status) => eprintln!("The HTTP MCP stopped with {status}"),
        Err(error) => eprintln!("Cannot watch the HTTP MCP: {error}"),
    }

    ExitCode::FAILURE
}
