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

//! Shows my worktrees and the PRs I review in the terminal.

use std::env;
use std::path::Path;
use std::process::ExitCode;

use jam_board_tui::hidden;
use jam_board_tui::run::run;
use jam_factory_store::root::{resolve_github_user, resolve_port};

fn main() -> ExitCode {
    let result = env::home_dir()
        .ok_or_else(|| "Cannot find the home folder".to_string())
        .and_then(|home| {
            let (port, user) = config(&home)?;

            run(port, user, hidden::file(&home))
        });

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("jam-board-tui: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The server port and the GitHub user from the config of the home folder `home`.
fn config(home: &Path) -> Result<(u16, String), String> {
    let port = resolve_port(home).map_err(|error| error.to_string())?;

    let user = resolve_github_user(home)
        .map_err(|error| error.to_string())?
        .ok_or("~/.jam-factory/config.json has no githubUser")?;

    Ok((port, user))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn write_config(home: &Path, text: &str) {
        let dir = home.join(".jam-factory");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("config.json"), text).unwrap();
    }

    #[test]
    fn a_config_without_github_user_is_an_error() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{"repos": []}"#);

        let error = config(home.path()).unwrap_err();

        assert!(error.contains("githubUser"), "{error}");
    }

    #[test]
    fn a_config_with_github_user_gives_the_port_and_user() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), r#"{"githubUser":"me","port":9000,"repos":[]}"#);

        assert_eq!(config(home.path()), Ok((9000, "me".to_string())));
    }
}
