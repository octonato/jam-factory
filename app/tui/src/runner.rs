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

//! Runs the external programs of the key actions.

use std::process::Command;

/// Runs a program and waits for it to exit.
pub trait Runner: Send + Sync {
    /// Runs `program` with `args`, Returns its stdout. On failure, returns the trimmed stderr, the exit status or the start error.
    fn run(&self, program: &str, args: &[String]) -> Result<String, String>;

    /// Runs `program` with `args` in the folder `folder`, like `run`.
    fn run_in(&self, folder: &str, program: &str, args: &[String]) -> Result<String, String>;
}

/// Runs programs with `std::process::Command`.
pub struct SystemRunner;

impl Runner for SystemRunner {
    fn run(&self, program: &str, args: &[String]) -> Result<String, String> {
        output(program, Command::new(program).args(args))
    }

    fn run_in(&self, folder: &str, program: &str, args: &[String]) -> Result<String, String> {
        output(
            program,
            Command::new(program).args(args).current_dir(folder),
        )
    }
}

/// Runs `command`, which starts `program`, and waits for it. Returns its stdout. On failure, returns the trimmed stderr, the exit status or the start error.
fn output(program: &str, command: &mut Command) -> Result<String, String> {
    let output = command
        .output()
        .map_err(|error| format!("Cannot run {program}: {error}"))?;

    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }

    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if stderr.is_empty() {
        Err(format!("{program} failed: {}", output.status))
    } else {
        Err(stderr)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the shell `script` with `SystemRunner`.
    fn sh(script: &str) -> Result<String, String> {
        SystemRunner.run("sh", &["-c".to_string(), script.to_string()])
    }

    #[test]
    fn the_system_runner_gives_stdout_or_the_failure() {
        assert_eq!(sh("echo out; echo noise >&2"), Ok("out\n".to_string()));
        assert_eq!(
            sh("echo out; echo ' boom ' >&2; exit 3"),
            Err("boom".to_string())
        );
        assert_eq!(sh("exit 3"), Err("sh failed: exit status: 3".to_string()));

        let missing = SystemRunner.run("jam-board-no-such-program", &[]);

        assert!(
            missing
                .as_ref()
                .is_err_and(|error| error.starts_with("Cannot run jam-board-no-such-program: ")),
            "{missing:?}"
        );
    }

    #[test]
    fn the_system_runner_runs_in_the_folder() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().canonicalize().unwrap();
        let path = path.to_str().unwrap();

        let pwd = SystemRunner.run_in(path, "sh", &["-c".to_string(), "pwd -P".to_string()]);

        assert_eq!(pwd, Ok(format!("{path}\n")));
    }
}
