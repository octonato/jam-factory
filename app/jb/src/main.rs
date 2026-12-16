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

//! Opens the Jam Board page of a worktree of the configured repos in the default browser.

use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use jam_board_core::server::repos::{FixedRepos, RepoList, is_worktree};
use jam_factory_store::root::{resolve_port, resolve_repos};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

const USAGE: &str = "Usage: jb [dir]\n\nOpens the Jam Board page of the worktree that holds dir, or the current folder, in the default browser.";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();

    if matches!(args.as_slice(), [flag] if flag == "-h" || flag == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }

    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("jb: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Opens the page of the worktree that holds the folder in `args`, or the current folder.
fn run(args: &[String]) -> Result<(), String> {
    let dir = match args {
        [] => env::current_dir().map_err(|e| format!("Cannot read the current folder: {e}"))?,
        [dir] if !dir.starts_with('-') => PathBuf::from(dir),
        _ => return Err(USAGE.to_string()),
    };

    let home = env::home_dir().ok_or("Cannot find the home folder")?;

    open(&worktree_page(&home, &dir)?)
}

/// Returns the page URL of the worktree that holds `dir`, from the config of the home folder `home`.
fn worktree_page(home: &Path, dir: &Path) -> Result<String, String> {
    let paths = resolve_repos(home).map_err(|e| e.to_string())?;
    let worktree = worktree_of(&FixedRepos(paths), dir)?;

    let port = resolve_port(home).map_err(|e| e.to_string())?;

    page_url(port, &worktree)
}

/// Returns the top folder of the git worktree that holds `dir`, when it is a linked worktree of `repos`.
fn worktree_of(repos: &dyn RepoList, dir: &Path) -> Result<PathBuf, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .map_err(|e| format!("Cannot run git: {e}"))?;

    if !output.status.success() {
        return Err(format!("{} is not in a git worktree", dir.display()));
    }

    let top = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());

    if !is_worktree(repos, &top) {
        return Err(format!(
            "{} is not a linked worktree of a repo in ~/.jam-factory/config.json",
            top.display()
        ));
    }

    Ok(top)
}

/// Returns the URL of the Jam Board page of the worktree at `path`, on the server at `port`.
fn page_url(port: u16, path: &Path) -> Result<String, String> {
    let path = path
        .to_str()
        .ok_or_else(|| format!("{} is not valid UTF-8", path.display()))?;

    Ok(format!(
        "http://127.0.0.1:{port}/dashboard.html#/worktree/{}",
        utf8_percent_encode(path, NON_ALPHANUMERIC)
    ))
}

/// Opens `url` in the default browser with the macOS `open` command.
fn open(url: &str) -> Result<(), String> {
    let status = Command::new("open")
        .arg(url)
        .status()
        .map_err(|e| format!("Cannot run open: {e}"))?;

    if !status.success() {
        return Err(format!("open {url} failed: {status}"));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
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

    /// The canonical main checkout `o/r/main` under `dir` and its linked worktree `o/r/feature x`.
    fn repo_with_worktree(dir: &Path) -> (PathBuf, PathBuf) {
        let dir = fs::canonicalize(dir).unwrap();
        let main = dir.join("o/r/main");
        let linked = dir.join("o/r/feature x");

        git(&dir, &["init", "-q", "-b", "main", "o/r/main"]);
        git(
            &main,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "init",
            ],
        );
        git(
            &main,
            &["worktree", "add", "-q", "-b", "feature", "../feature x"],
        );

        (main, linked)
    }

    #[test]
    fn finds_the_linked_worktree_from_its_top_or_a_subfolder() {
        let dir = tempfile::tempdir().unwrap();
        let (main, linked) = repo_with_worktree(dir.path());
        let sub = linked.join("a/b");
        fs::create_dir_all(&sub).unwrap();

        let repos = FixedRepos(vec![main]);

        assert_eq!(worktree_of(&repos, &linked), Ok(linked.clone()));
        assert_eq!(worktree_of(&repos, &sub), Ok(linked));
    }

    #[test]
    fn rejects_a_main_checkout_an_unlisted_repo_and_a_plain_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (main, linked) = repo_with_worktree(dir.path());
        let plain = tempfile::tempdir().unwrap();

        let listed = FixedRepos(vec![main.clone()]);
        let unlisted = FixedRepos(vec![]);

        assert!(worktree_of(&listed, &main).is_err());
        assert!(worktree_of(&unlisted, &linked).is_err());
        assert!(worktree_of(&listed, plain.path()).is_err());
    }

    #[test]
    fn the_page_url_carries_the_port_and_the_encoded_worktree() {
        assert_eq!(
            page_url(8731, Path::new("/a/feature x+y")),
            Ok("http://127.0.0.1:8731/dashboard.html#/worktree/%2Fa%2Ffeature%20x%2By".to_string())
        );
    }

    #[test]
    fn the_worktree_page_uses_the_configured_repos_and_port() {
        let dir = tempfile::tempdir().unwrap();
        let (main, linked) = repo_with_worktree(dir.path());

        let home = tempfile::tempdir().unwrap();
        let config = home.path().join(".jam-factory");
        fs::create_dir_all(&config).unwrap();
        fs::write(
            config.join("config.json"),
            format!(
                r#"{{"port": 9000, "repos": {{"o/r": {{"location": {:?}}}}}}}"#,
                main.to_str().unwrap()
            ),
        )
        .unwrap();

        assert_eq!(worktree_page(home.path(), &linked), page_url(9000, &linked));
        assert!(worktree_page(home.path(), &main).is_err());
    }
}
