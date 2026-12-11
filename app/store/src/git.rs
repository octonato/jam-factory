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

//! Gives the git options and environment that turn off the commands a repo's config can run.

use std::env;
use std::ffi::OsString;
use std::process::Command;

/// The Homebrew folders at the end of the `PATH` of every program.
const BREW_FOLDERS: &str = "/opt/homebrew/bin:/usr/local/bin";

/// The current `PATH`, then the Homebrew folders.
pub fn path_with_brew() -> OsString {
    let mut path = env::var_os("PATH").unwrap_or_default();
    path.push(":");
    path.push(BREW_FOLDERS);
    path
}

/// The git config that turns off the hooks, pagers, external diffs, submodule diffs and signature checks a repo can set.
pub const SAFE_CONFIG: [&str; 6] = [
    "core.fsmonitor=false",
    "core.hooksPath=/dev/null",
    "core.pager=cat",
    "diff.external=",
    "diff.submodule=short",
    "log.showSignature=false",
];

/// The environment that keeps git from reading the system config and from fetching missing objects.
pub const SAFE_ENV: [(&str, &str); 3] = [
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_NO_LAZY_FETCH", "1"),
    ("GIT_ALLOW_PROTOCOL", ""),
];

/// The git config that turns off the fsmonitor and the hooks a repo can set.
pub const NO_HOOKS_CONFIG: [&str; 2] = ["core.fsmonitor=false", "core.hooksPath=/dev/null"];

/// The hardening of a git call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitMode {
    /// `SAFE_CONFIG` and `SAFE_ENV`, for a call that stays local.
    Safe,

    /// `NO_HOOKS_CONFIG` only, for a call that reaches a remote or commits.
    NoHooks,
}

impl GitMode {
    /// The global options of git in this mode: `--no-pager`, then `-c` and each config setting.
    pub fn options(self) -> Vec<&'static str> {
        let config: &[&str] = match self {
            GitMode::Safe => &SAFE_CONFIG,
            GitMode::NoHooks => &NO_HOOKS_CONFIG,
        };

        let mut options = vec!["--no-pager"];
        options.extend(config.iter().flat_map(|setting| ["-c", *setting]));
        options
    }

    /// The environment of git in this mode.
    pub fn env(self) -> &'static [(&'static str, &'static str)] {
        match self {
            GitMode::Safe => &SAFE_ENV,
            GitMode::NoHooks => &[],
        }
    }

    /// A `git` command with the environment and the global options of this mode.
    pub fn command(self) -> Command {
        let mut command = Command::new("git");
        command
            .envs(self.env().iter().copied())
            .args(self.options());
        command
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::process::Stdio;

    use super::*;

    /// Runs `git args` in `dir`, without the user and system git config.
    fn git(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();

        assert!(status.success(), "git {args:?}");
    }

    /// A repo in `dir` with one commit and a changed file, whose `core.fsmonitor` and pre-commit hook create the returned marker, or `None` without git.
    fn repo_with_marker_commands(dir: &Path) -> Option<PathBuf> {
        if Command::new("git").arg("--version").output().is_err() {
            return None;
        }

        let script = dir.join("marker.sh");
        let marker = dir.join("marker");
        fs::write(
            &script,
            format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();

        let repo = dir.join("repo");
        let script = script.to_str().unwrap();

        git(dir, &["init", "-q", "repo"]);
        fs::write(repo.join("f.txt"), "one\n").unwrap();
        git(&repo, &["add", "f.txt"]);
        git(
            &repo,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-q",
                "-m",
                "one",
            ],
        );
        fs::write(repo.join("f.txt"), "two\n").unwrap();

        git(&repo, &["config", "core.fsmonitor", script]);

        let hooks = repo.join(".git/hooks");
        fs::create_dir_all(&hooks).unwrap();
        fs::copy(script, hooks.join("pre-commit")).unwrap();

        Some(marker)
    }

    /// Runs `command` with `args` in `repo`.
    fn run(mut command: Command, repo: &Path, args: &[&str]) {
        let status = command
            .arg("-C")
            .arg(repo)
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();

        assert!(status.success(), "git {args:?}");
    }

    #[test]
    fn options_put_no_pager_before_each_setting() {
        assert_eq!(
            GitMode::NoHooks.options(),
            [
                "--no-pager",
                "-c",
                "core.fsmonitor=false",
                "-c",
                "core.hooksPath=/dev/null"
            ]
        );

        let safe = GitMode::Safe.options();
        assert_eq!(safe.len(), 13);
        assert_eq!(safe[..3], ["--no-pager", "-c", "core.fsmonitor=false"]);
        assert_eq!(safe[11..], ["-c", "log.showSignature=false"]);
    }

    #[test]
    fn only_safe_mode_sets_the_environment() {
        assert_eq!(GitMode::Safe.env(), SAFE_ENV);
        assert!(GitMode::NoHooks.env().is_empty());
    }

    #[test]
    fn neither_mode_runs_the_fsmonitor_or_hooks_of_the_repo() {
        let dir = tempfile::tempdir().unwrap();
        let Some(marker) = repo_with_marker_commands(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let repo = dir.path().join("repo");

        run(Command::new("git"), &repo, &["status", "--porcelain"]);
        assert!(marker.exists(), "plain git runs the fsmonitor");
        fs::remove_file(&marker).unwrap();

        for mode in [GitMode::Safe, GitMode::NoHooks] {
            run(mode.command(), &repo, &["status", "--porcelain"]);
            run(mode.command(), &repo, &["diff", "--numstat", "HEAD"]);
            run(mode.command(), &repo, &["add", "f.txt"]);

            assert!(!marker.exists(), "{mode:?}");
        }

        let identity = ["-c", "user.name=t", "-c", "user.email=t@t"];
        let commit = [identity.as_slice(), &["commit", "-q", "-m", "two"]].concat();
        run(GitMode::NoHooks.command(), &repo, &commit);

        assert!(!marker.exists());
    }
}
