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

use jam_board::hidden;
use jam_board::rex::QuickTerminal;
use jam_board::run::run;
use jam_factory_store::root::{resolve_github_user, resolve_port};

/// The flag that keeps the Rex quick terminal hidden after a switch.
const HIDE_QUICK_TERMINAL: &str = "--hide-quick-terminal";

fn main() -> ExitCode {
    let result = quick_terminal(env::args().skip(1)).and_then(|quick_terminal| {
        let home = env::home_dir().ok_or("Cannot find the home folder")?;
        let (port, user) = config(&home)?;

        run(port, user, hidden::file(&home), quick_terminal)
    });

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("jam-board: {error}");
            ExitCode::FAILURE
        }
    }
}

/// What to do with the Rex quick terminal after a switch, from the command-line arguments `args`.
fn quick_terminal(args: impl Iterator<Item = String>) -> Result<QuickTerminal, String> {
    let mut quick_terminal = QuickTerminal::Reopen;

    for arg in args {
        if arg != HIDE_QUICK_TERMINAL {
            return Err(format!(
                "unknown argument {arg}. Usage: jam-board [{HIDE_QUICK_TERMINAL}]"
            ));
        }

        quick_terminal = QuickTerminal::Hide;
    }

    Ok(quick_terminal)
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

    fn args(args: &[&str]) -> impl Iterator<Item = String> {
        args.iter()
            .map(|arg| arg.to_string())
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn the_quick_terminal_reopens_without_the_flag_and_stays_hidden_with_it() {
        assert_eq!(quick_terminal(args(&[])), Ok(QuickTerminal::Reopen));
        assert_eq!(
            quick_terminal(args(&["--hide-quick-terminal"])),
            Ok(QuickTerminal::Hide)
        );
    }

    #[test]
    fn an_unknown_argument_is_an_error() {
        assert_eq!(
            quick_terminal(args(&["--nope"])),
            Err("unknown argument --nope. Usage: jam-board [--hide-quick-terminal]".to_string())
        );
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
