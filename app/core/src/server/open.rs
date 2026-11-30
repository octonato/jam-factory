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

//! Opens a session's worktree or a configured worktree in a tool, or its pull request or repository on GitHub.
//! Routes: `POST /api/open/<tool>/<org>/<repo>/<branch>/<id>` and `POST /api/open/<tool>?path=<worktree>`.
//! The query fields `file=<path>` and `line=<n>` open a file of the worktree at a line in Zed or IntelliJ.

use std::path::{Path, PathBuf};
use std::process::Command;

use jam_factory_store::git::GitMode;
use jam_factory_store::sessions::SESSION_FILE;

use super::api::{
    Segments, configured_worktree, error_response, query_field, same_origin, segments, session_ref,
    worktree,
};
use super::http::{Request, Response};
use super::repos::RepoList;
use crate::store::Store;

const TEXT: &str = "text/plain; charset=utf-8";

/// A `sh` script that opens the open pull request of the worktree `$1` on GitHub, or its repository page when it has none.
const GITHUB_SCRIPT: &str = r#"cd "$1" || exit 1
PATH="$PATH:/opt/homebrew/bin:/usr/local/bin"
url=$(gh pr view --json url,state --jq 'select(.state == "OPEN") | .url' 2>/dev/null)
if [ -z "$url" ]; then
    url=$(gh repo view --json url --jq .url) || exit 1
fi
open "$url"
"#;

/// A `sh` script that runs the CLI of the installed Zed app, or of `/Applications/Zed.app` when none is found, with its arguments.
const ZED_SCRIPT: &str = r#"app=$(mdfind "kMDItemCFBundleIdentifier == 'dev.zed.Zed'" 2>/dev/null | head -n 1)
if [ -z "$app" ]; then
    app=/Applications/Zed.app
fi
exec "$app/Contents/MacOS/cli" "$@"
"#;

/// A file to open, and its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileTarget {
    pub file: PathBuf,
    pub line: Option<u32>,
}

/// A tool that opens a worktree, or its pull request or repository on GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    IntelliJ,
    Zed,
    ITerm,
    GitHub,
}

impl Tool {
    /// The tool with the id `id`.
    pub fn parse(id: &str) -> Option<Tool> {
        match id {
            "intellij" => Some(Tool::IntelliJ),
            "zed" => Some(Tool::Zed),
            "iterm" => Some(Tool::ITerm),
            "github" => Some(Tool::GitHub),
            _ => None,
        }
    }

    /// The program and arguments that open `worktree` in this tool.
    pub fn command(&self, worktree: &Path) -> (String, Vec<String>) {
        let worktree = worktree.to_string_lossy().into_owned();

        match self {
            Tool::IntelliJ => open_app("IntelliJ IDEA", worktree),
            Tool::Zed => open_app("Zed", worktree),
            Tool::ITerm => (
                "osascript".to_string(),
                vec!["-e".to_string(), iterm_script(&worktree)],
            ),
            Tool::GitHub => (
                "sh".to_string(),
                vec![
                    "-c".to_string(),
                    GITHUB_SCRIPT.to_string(),
                    "sh".to_string(),
                    worktree,
                ],
            ),
        }
    }

    /// The program and arguments that open `worktree` with `target` in this tool, if it opens files.
    pub fn file_command(
        &self,
        worktree: &Path,
        target: &FileTarget,
    ) -> Option<(String, Vec<String>)> {
        let worktree = worktree.to_string_lossy().into_owned();
        let file = target.file.to_string_lossy().into_owned();

        match self {
            Tool::IntelliJ => {
                let mut args = vec![
                    "-na".to_string(),
                    "IntelliJ IDEA".to_string(),
                    "--args".to_string(),
                    worktree,
                ];
                if let Some(line) = target.line {
                    args.extend(["--line".to_string(), line.to_string()]);
                }
                args.push(file);

                Some(("open".to_string(), args))
            }

            Tool::Zed => {
                let file = match target.line {
                    Some(line) => format!("{file}:{line}"),
                    None => file,
                };
                let args = vec![
                    "-c".to_string(),
                    ZED_SCRIPT.to_string(),
                    "sh".to_string(),
                    worktree,
                    file,
                ];

                Some(("sh".to_string(), args))
            }

            Tool::ITerm | Tool::GitHub => None,
        }
    }
}

/// Lists the files of a worktree.
pub trait Lister {
    /// The files of `worktree`, relative to it, or an empty list when git fails.
    fn files(&self, worktree: &Path) -> Vec<String>;
}

/// Lists a worktree's files with `git ls-files`: tracked and untracked, minus ignored. Sorted by path.
pub struct GitLister;

impl Lister for GitLister {
    fn files(&self, worktree: &Path) -> Vec<String> {
        let output = GitMode::Safe
            .command()
            .arg("-C")
            .arg(worktree)
            .args([
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
            ])
            .output();

        let mut files: Vec<String> = match output {
            Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout)
                .split('\0')
                .filter(|file| !file.is_empty())
                .map(str::to_string)
                .collect(),
            _ => Vec::new(),
        };

        files.sort();
        files
    }
}

/// Runs a program and waits for it to exit.
pub trait Runner {
    /// Runs `program` with `args`, giving its stderr or the start error on failure.
    fn run(&self, program: &str, args: &[String]) -> Result<(), String>;
}

/// Runs programs with `std::process::Command`.
pub struct SystemRunner;

impl Runner for SystemRunner {
    fn run(&self, program: &str, args: &[String]) -> Result<(), String> {
        let output = Command::new(program)
            .args(args)
            .output()
            .map_err(|error| error.to_string())?;

        if output.status.success() {
            return Ok(());
        }

        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.is_empty() {
            Err(output.status.to_string())
        } else {
            Err(stderr)
        }
    }
}

/// Answers `POST` with `store` and `repos`.
pub fn post(store: &dyn Store, repos: &dyn RepoList, request: &Request) -> Response {
    post_with(store, repos, request, &SystemRunner, &GitLister)
}

/// Answers `POST` with `store` and `repos`. Finds bare file names with `lister` and runs the tool with `runner`.
pub fn post_with(
    store: &dyn Store,
    repos: &dyn RepoList,
    request: &Request,
    runner: &dyn Runner,
    lister: &dyn Lister,
) -> Response {
    if !same_origin(request) {
        return Response::error(403);
    }

    let segments = segments(&request.target);

    let (tool, session) = match segments.as_slice() {
        ["", "api", "open", tool] => (tool, None),
        ["", "api", "open", tool, org, repo, branch, id] => {
            (tool, Some([*org, *repo, *branch, *id]))
        }
        _ => return Response::error(404),
    };

    let Some(tool) = Tool::parse(tool) else {
        return Response::error(404);
    };

    let worktree = match session {
        Some(session) => session_worktree(store, session),
        None => configured_worktree(repos, &request.target).ok_or_else(|| Response::error(404)),
    };

    let worktree = match worktree {
        Ok(worktree) => worktree,
        Err(response) => return response,
    };

    let command = match query_field(&request.target, "file").filter(|file| !file.is_empty()) {
        Some(file) => {
            let line = query_line(&request.target);
            let target = file_target(&worktree, &file, line, lister);
            tool.file_command(&worktree, &target)
        }
        None => Some(tool.command(&worktree)),
    };

    let Some((program, args)) = command else {
        return Response::error(404);
    };

    match runner.run(&program, &args) {
        Ok(()) => Response::new(204, TEXT, Vec::new()),
        Err(error) => Response::new(500, TEXT, error.into_bytes()),
    }
}

/// The positive number in the `line` field of the query in `target`, if any.
fn query_line(target: &str) -> Option<u32> {
    query_field(target, "line")
        .and_then(|line| line.parse().ok())
        .filter(|line| *line > 0)
}

/// The file `file` of `worktree` at `line`. A bare name resolves to the first listed file with that name.
fn file_target(worktree: &Path, file: &str, line: Option<u32>, lister: &dyn Lister) -> FileTarget {
    let file = if file.contains('/') {
        worktree.join(file)
    } else {
        let listed = listed_file(worktree, file, lister);
        worktree.join(listed.as_deref().unwrap_or(file))
    };

    FileTarget { file, line }
}

/// The first file `lister` gives for `worktree` that is named `name`, if any.
fn listed_file(worktree: &Path, name: &str, lister: &dyn Lister) -> Option<String> {
    let suffix = format!("/{name}");

    lister
        .files(worktree)
        .into_iter()
        .find(|file| file == name || file.ends_with(&suffix))
}

/// The worktree of the session named by the percent-encoded segments `session`, or the error response.
fn session_worktree(store: &dyn Store, session: Segments) -> Result<PathBuf, Response> {
    let session = session_ref(session)
        .and_then(|s| store.read_file(&s, SESSION_FILE))
        .map_err(|error| error_response(&error))?;

    worktree(&session.content).ok_or_else(|| Response::error(404))
}

/// The `open -a <app> <worktree>` command.
fn open_app(app: &str, worktree: String) -> (String, Vec<String>) {
    let args = vec!["-a".to_string(), app.to_string(), worktree];
    ("open".to_string(), args)
}

/// An AppleScript that focuses the iTerm session in `worktree`, or opens a tab there.
fn iterm_script(worktree: &str) -> String {
    let path = applescript_escape(worktree);
    let cd = applescript_escape(&format!("cd {}", shell_single_quote(worktree)));

    format!(
        r#"tell application "iTerm"
    repeat with aWindow in windows
        repeat with aTab in tabs of aWindow
            repeat with aSession in sessions of aTab
                tell aSession to set sessionPath to (variable named "path")
                if sessionPath is "{path}" then
                    select aWindow
                    select aTab
                    select aSession
                    activate
                    return
                end if
            end repeat
        end repeat
    end repeat

    activate
    if (count of windows) = 0 then
        create window with default profile
    else
        tell current window to create tab with default profile
    end if
    tell current session of current window to write text "{cd}"
end tell"#
    )
}

/// Wraps `s` in single quotes for a POSIX shell, escaping embedded single quotes.
fn shell_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Escapes `s` for an AppleScript double-quoted string literal.
fn applescript_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;
    use std::path::PathBuf;
    use std::process::Stdio;

    use jam_factory_store::StoreError;
    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    use serde_json::Value;

    use super::*;
    use crate::server::fake_store::FakeStore;
    use crate::server::repos::FixedRepos;

    const TARGET: &str = "/api/open/zed/o/stack/main/a";

    /// A runner that records each call and gives `result`.
    struct RecordingRunner {
        calls: RefCell<Vec<(String, Vec<String>)>>,
        result: Result<(), String>,
    }

    impl RecordingRunner {
        fn new(result: Result<(), String>) -> RecordingRunner {
            RecordingRunner {
                calls: RefCell::new(Vec::new()),
                result,
            }
        }
    }

    impl Runner for RecordingRunner {
        fn run(&self, program: &str, args: &[String]) -> Result<(), String> {
            let call = (program.to_string(), args.to_vec());
            self.calls.borrow_mut().push(call);
            self.result.clone()
        }
    }

    /// A store holding the session `o/stack/main/a`, and that session's worktree.
    struct Fixture {
        store: FakeStore,
        worktree: PathBuf,
        _dir: tempfile::TempDir,
    }

    impl Fixture {
        fn write_session(&self, session: &Value) {
            self.store.write("session.json", &session.to_string());
        }
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let worktree = dir.path().join("worktree");
        fs::create_dir(&worktree).unwrap();

        let f = Fixture {
            store: FakeStore::default(),
            worktree,
            _dir: dir,
        };
        f.write_session(&serde_json::json!({ "worktree": f.worktree }));
        f
    }

    fn request(target: &str, headers: &[(&str, &str)]) -> Request {
        let mut all = vec![("Host".to_string(), "127.0.0.1:1".to_string())];
        for (name, value) in headers {
            all.push((name.to_string(), value.to_string()));
        }

        Request {
            method: "POST".to_string(),
            target: target.to_string(),
            headers: all,
            body: Vec::new(),
        }
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    fn command(program: &str, args: &[&str]) -> (String, Vec<String>) {
        (program.to_string(), strings(args))
    }

    /// The `/api/open/<tool>` target that opens the folder `path`.
    fn open_target(tool: &str, path: &Path) -> String {
        let path = utf8_percent_encode(&path.to_string_lossy(), NON_ALPHANUMERIC).to_string();
        format!("/api/open/{tool}?path={path}")
    }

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

    /// The canonical main checkout `o/r/main` under `dir` and its linked worktree `o/r/work tree's`, or `None` without git.
    fn repo_with_worktree(dir: &Path) -> Option<(PathBuf, PathBuf)> {
        if Command::new("git").arg("--version").output().is_err() {
            return None;
        }

        let dir = fs::canonicalize(dir).unwrap();
        let main = dir.join("o/r/main");
        let linked = dir.join("o/r/work tree's");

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
            &["worktree", "add", "-q", "-b", "work", "../work tree's"],
        );

        Some((main, linked))
    }

    /// Makes `dir` a git repository that tracks the empty files `files`, or returns `false` when git is missing.
    fn track(dir: &Path, files: &[&str]) -> bool {
        if Command::new("git").arg("--version").output().is_err() {
            return false;
        }

        git(dir, &["init", "-q"]);
        create(dir, files);
        git(dir, &["add", "."]);
        true
    }

    /// Writes the empty files `files` under `dir`.
    fn create(dir: &Path, files: &[&str]) {
        for file in files {
            let file = dir.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        }
    }

    /// Posts `target` for the fixture's session, running the tool with `runner`.
    fn post_file(f: &Fixture, target: &str, runner: &RecordingRunner) -> Response {
        post_with(
            &f.store,
            &FixedRepos(vec![]),
            &request(target, &[]),
            runner,
            &GitLister,
        )
    }

    /// The Zed command that opens `worktree` with the file argument `file`.
    fn zed(worktree: &Path, file: &str) -> (String, Vec<String>) {
        let worktree = worktree.to_string_lossy();
        command("sh", &["-c", ZED_SCRIPT, "sh", &worktree, file])
    }

    /// The file `file` of `worktree`, with the suffix `suffix`.
    fn file_arg(worktree: &Path, file: &str, suffix: &str) -> String {
        format!("{}{suffix}", worktree.join(file).display())
    }

    /// A folder with stub programs in `bin/`, and the worktree `work tree/`.
    struct Stubs {
        dir: tempfile::TempDir,
    }

    impl Stubs {
        /// Stubs where `gh` runs its `--jq` filter on the pull request `pr` (state and url) or on the repository at `repo`, if `jq` is on `PATH`.
        fn github(pr: Option<(&str, &str)>, repo: &str) -> Option<Stubs> {
            let jq = find_program("jq")?;
            let repo = serde_json::json!({ "url": repo }).to_string();

            let pr = match pr {
                Some((state, url)) => {
                    let record = serde_json::json!({ "state": state, "url": url }).to_string();
                    format!("record={}", shell_single_quote(&record))
                }
                None => "echo 'no pull requests found' >&2; exit 1".to_string(),
            };

            let gh = format!(
                r#"case "$1" in
    pr) {pr} ;;
    repo) record={repo} ;;
esac
while [ $# -gt 0 ]; do
    if [ "$1" = --jq ]; then filter=$2; fi
    shift
done
printf '%s' "$record" | {jq} -r "$filter"
"#,
                repo = shell_single_quote(&repo),
                jq = shell_single_quote(&jq.to_string_lossy()),
            );

            Some(Stubs::new(&gh))
        }

        /// Stubs where `gh` prints `error` to stderr and exits 1.
        fn failing(error: &str) -> Stubs {
            Stubs::new(&format!("echo {} >&2\nexit 1\n", shell_single_quote(error)))
        }

        /// Stubs where `gh` runs the shell script `gh`.
        fn new(gh: &str) -> Stubs {
            let stubs = Stubs::empty();
            let bin = stubs.dir.path().join("bin");

            write_program(&bin.join("gh"), gh);

            let open = format!("printf '%s' \"$1\" > {}\n", stubs.opened_file());
            write_program(&bin.join("open"), &open);

            stubs
        }

        /// Stubs where `mdfind` finds `Zed Test.app`. Its `cli` writes its arguments to `opened`, one per line.
        fn zed() -> Stubs {
            let stubs = Stubs::empty();
            let app = stubs.dir.path().join("Zed Test.app");
            let macos = app.join("Contents/MacOS");
            fs::create_dir_all(&macos).unwrap();

            let cli = format!("printf '%s\\n' \"$@\" > {}\n", stubs.opened_file());
            write_program(&macos.join("cli"), &cli);

            let mdfind = format!(
                r#"if [ "$1" = {query} ]; then
    printf '%s\n' {app} /other/Zed.app
else
    echo /nowhere
fi
"#,
                query = shell_single_quote("kMDItemCFBundleIdentifier == 'dev.zed.Zed'"),
                app = shell_single_quote(&app.to_string_lossy()),
            );
            write_program(&stubs.dir.path().join("bin/mdfind"), &mdfind);

            stubs
        }

        /// An empty `bin/` and the worktree `work tree/`.
        fn empty() -> Stubs {
            let dir = tempfile::tempdir().unwrap();
            fs::create_dir(dir.path().join("bin")).unwrap();
            fs::create_dir(dir.path().join("work tree")).unwrap();

            Stubs { dir }
        }

        /// The worktree `work tree/`.
        fn worktree(&self) -> PathBuf {
            self.dir.path().join("work tree")
        }

        /// Runs `GITHUB_SCRIPT` on the worktree with only the stubs and the system folders on `PATH`.
        fn run(&self) -> Result<(), String> {
            let worktree = self.worktree();
            let worktree = worktree.to_string_lossy();

            self.run_command("sh", &strings(&["-c", GITHUB_SCRIPT, "sh", &worktree]))
        }

        /// Runs `program` with `args` with only the stubs and the system folders on `PATH`.
        fn run_command(&self, program: &str, args: &[String]) -> Result<(), String> {
            let bin = self.dir.path().join("bin");
            let path = format!("PATH={}:/usr/bin:/bin", bin.display());

            let mut all = vec![path, program.to_string()];
            all.extend_from_slice(args);
            SystemRunner.run("env", &all)
        }

        /// The arguments the `open` or `cli` stub got, if it ran.
        fn opened(&self) -> Option<String> {
            fs::read_to_string(self.dir.path().join("opened")).ok()
        }

        /// The file `opened`, quoted for a POSIX shell.
        fn opened_file(&self) -> String {
            shell_single_quote(&self.dir.path().join("opened").to_string_lossy())
        }
    }

    /// The file `name` in the first folder on `PATH` that has it.
    fn find_program(name: &str) -> Option<PathBuf> {
        let path = std::env::var_os("PATH")?;

        std::env::split_paths(&path)
            .map(|folder| folder.join(name))
            .find(|file| file.is_file())
    }

    /// Writes the executable shell script `body` to `file`.
    fn write_program(file: &Path, body: &str) {
        use std::os::unix::fs::PermissionsExt;

        fs::write(file, format!("#!/bin/sh\n{body}")).unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn tools_build_their_commands() {
        let worktree = Path::new("/w x");

        assert_eq!(
            Tool::IntelliJ.command(worktree),
            command("open", &["-a", "IntelliJ IDEA", "/w x"])
        );
        assert_eq!(
            Tool::Zed.command(worktree),
            command("open", &["-a", "Zed", "/w x"])
        );

        let (program, args) = Tool::ITerm.command(worktree);
        assert_eq!(program, "osascript");
        assert_eq!(args[0], "-e");
        assert_eq!(args[1], iterm_script("/w x"));
    }

    #[test]
    fn unknown_tool_is_none() {
        assert_eq!(Tool::parse("vim"), None);
        assert_eq!(Tool::parse("intellij"), Some(Tool::IntelliJ));
        assert_eq!(Tool::parse("zed"), Some(Tool::Zed));
        assert_eq!(Tool::parse("iterm"), Some(Tool::ITerm));
        assert_eq!(Tool::parse("github"), Some(Tool::GitHub));
    }

    #[test]
    fn github_passes_the_worktree_as_an_argument() {
        let (program, args) = Tool::GitHub.command(Path::new("/w x"));

        assert_eq!(program, "sh");
        assert_eq!(args, strings(&["-c", GITHUB_SCRIPT, "sh", "/w x"]));
    }

    #[test]
    fn editors_build_file_commands() {
        let worktree = Path::new("/w x");
        let at = |line| FileTarget {
            file: PathBuf::from("/w x/a b.rs"),
            line,
        };

        assert_eq!(
            Tool::IntelliJ.file_command(worktree, &at(Some(12))),
            Some(command(
                "open",
                &[
                    "-na",
                    "IntelliJ IDEA",
                    "--args",
                    "/w x",
                    "--line",
                    "12",
                    "/w x/a b.rs"
                ]
            ))
        );
        assert_eq!(
            Tool::Zed.file_command(worktree, &at(Some(12))),
            Some(command(
                "sh",
                &["-c", ZED_SCRIPT, "sh", "/w x", "/w x/a b.rs:12"]
            ))
        );

        assert_eq!(
            Tool::IntelliJ.file_command(worktree, &at(None)),
            Some(command(
                "open",
                &["-na", "IntelliJ IDEA", "--args", "/w x", "/w x/a b.rs"]
            ))
        );
        assert_eq!(
            Tool::Zed.file_command(worktree, &at(None)),
            Some(command(
                "sh",
                &["-c", ZED_SCRIPT, "sh", "/w x", "/w x/a b.rs"]
            ))
        );

        assert_eq!(Tool::ITerm.file_command(worktree, &at(Some(12))), None);
        assert_eq!(Tool::GitHub.file_command(worktree, &at(Some(12))), None);
    }

    #[test]
    fn zed_script_runs_the_bundle_cli() {
        let stubs = Stubs::zed();
        let worktree = stubs.worktree();
        let target = FileTarget {
            file: worktree.join("a b.rs"),
            line: Some(12),
        };
        let (program, args) = Tool::Zed.file_command(&worktree, &target).unwrap();

        assert_eq!(stubs.run_command(&program, &args), Ok(()));
        assert_eq!(
            stubs.opened(),
            Some(format!(
                "{}\n{}:12\n",
                worktree.display(),
                target.file.display()
            ))
        );

        assert!(
            ZED_SCRIPT.contains("app=/Applications/Zed.app"),
            "{ZED_SCRIPT}"
        );
    }

    #[test]
    fn github_script_without_an_open_pr_opens_the_repo() {
        let pull = "https://github.com/o/r/pull/1";

        for pr in [Some(("MERGED", pull)), Some(("CLOSED", pull)), None] {
            let Some(stubs) = Stubs::github(pr, "https://github.com/o/r") else {
                eprintln!("skipped: jq is not on PATH");
                return;
            };

            assert_eq!(stubs.run(), Ok(()), "{pr:?}");
            assert_eq!(
                stubs.opened().as_deref(),
                Some("https://github.com/o/r"),
                "{pr:?}"
            );
        }
    }

    #[test]
    fn github_script_opens_the_pr_url() {
        let pr = Some(("OPEN", "https://github.com/o/r/pull/1"));
        let Some(stubs) = Stubs::github(pr, "https://github.com/o/r") else {
            eprintln!("skipped: jq is not on PATH");
            return;
        };

        assert_eq!(stubs.run(), Ok(()));
        assert_eq!(
            stubs.opened().as_deref(),
            Some("https://github.com/o/r/pull/1")
        );
    }

    #[test]
    fn github_script_gives_the_gh_error() {
        let stubs = Stubs::failing("not a git repository");

        assert_eq!(stubs.run(), Err("not a git repository".to_string()));
        assert_eq!(stubs.opened(), None);
    }

    #[test]
    fn iterm_script_quotes_the_worktree() {
        let script = iterm_script(r#"/a b/it's "q""#);

        assert!(
            script.contains(r#"write text "cd '/a b/it'\\''s \"q\"'""#),
            "{script}"
        );
        assert!(
            script.contains(r#"if sessionPath is "/a b/it's \"q\"" then"#),
            "{script}"
        );
        assert!(script.contains(r#"variable named "path""#), "{script}");
    }

    #[test]
    fn runs_the_tool_on_the_worktree() {
        let f = fixture();
        let runner = RecordingRunner::new(Ok(()));

        let response = post_with(
            &f.store,
            &FixedRepos(vec![]),
            &request(TARGET, &[]),
            &runner,
            &GitLister,
        );

        assert_eq!(response.status, 204);
        assert!(response.body.is_empty());
        assert_eq!(f.store.reads(), ["o/stack/main/a/session.json"]);

        let worktree = f.worktree.to_string_lossy().into_owned();
        assert_eq!(
            runner.calls.into_inner(),
            [command("open", &["-a", "Zed", worktree.as_str()])]
        );
    }

    #[test]
    fn runner_failure_is_500_with_the_error() {
        let f = fixture();
        let error = "Unable to find application named 'Zed'";
        let runner = RecordingRunner::new(Err(error.to_string()));

        let response = post_with(
            &f.store,
            &FixedRepos(vec![]),
            &request(TARGET, &[]),
            &runner,
            &GitLister,
        );

        assert_eq!(response.status, 500);
        assert_eq!(response.body, error.as_bytes());
    }

    #[test]
    fn store_failure_is_500_with_the_message() {
        let mut f = fixture();
        f.store.failure = Some(StoreError::Io("the disk is full".to_string()));
        let runner = RecordingRunner::new(Ok(()));

        let response = post_with(
            &f.store,
            &FixedRepos(vec![]),
            &request(TARGET, &[]),
            &runner,
            &GitLister,
        );

        assert_eq!(response.status, 500);
        assert_eq!(response.body, b"the disk is full");
        assert!(runner.calls.into_inner().is_empty());
    }

    #[test]
    fn missing_worktree_is_404() {
        let f = fixture();
        let runner = RecordingRunner::new(Ok(()));
        let gone = f.worktree.join("gone");
        let file = f.worktree.join("file");
        fs::write(&file, "").unwrap();

        for session in [
            serde_json::json!({ "worktree": 3 }),
            serde_json::json!({}),
            serde_json::json!({ "worktree": gone }),
            serde_json::json!({ "worktree": file }),
        ] {
            f.write_session(&session);

            let response = post_with(
                &f.store,
                &FixedRepos(vec![]),
                &request(TARGET, &[]),
                &runner,
                &GitLister,
            );

            assert_eq!(response.status, 404, "{session}");
        }

        f.store.write("session.json", "not json");
        let response = post_with(
            &f.store,
            &FixedRepos(vec![]),
            &request(TARGET, &[]),
            &runner,
            &GitLister,
        );

        assert_eq!(response.status, 404);
        assert!(runner.calls.into_inner().is_empty());
    }

    #[test]
    fn unknown_tool_or_session_is_404() {
        let f = fixture();
        let runner = RecordingRunner::new(Ok(()));

        for target in [
            "/api/open/vim/o/stack/main/a",
            "/api/open/zed/o/stack/main/b",
            "/api/open/zed/o/stack/main/a/extra",
            "/api/open/zed/stack/a",
            "/open/zed/stack/a",
        ] {
            let response = post_with(
                &f.store,
                &FixedRepos(vec![]),
                &request(target, &[]),
                &runner,
                &GitLister,
            );

            assert_eq!(response.status, 404, "{target}");
        }

        assert!(runner.calls.into_inner().is_empty());
    }

    #[test]
    fn bad_names_are_404() {
        let f = fixture();
        let runner = RecordingRunner::new(Ok(()));

        for target in [
            "/api/open/zed/%2e%2e/stack/main/a",
            "/api/open/zed/o/stack/main/..",
            "/api/open/zed/o/stack/main/.",
            "/api/open/zed/o/a%2Fb/main/a",
            "/api/open/zed/o/stack/main/a%5Cb",
            "/api/open/zed//stack/main/a",
            "/api/open/zed/o/%FF/main/a",
        ] {
            let response = post_with(
                &f.store,
                &FixedRepos(vec![]),
                &request(target, &[]),
                &runner,
                &GitLister,
            );

            assert_eq!(response.status, 404, "{target}");
        }

        assert!(f.store.reads().is_empty());
        assert!(runner.calls.into_inner().is_empty());
    }

    #[test]
    fn open_ignores_the_old_job_layout() {
        let f = fixture();
        let runner = RecordingRunner::new(Ok(()));
        f.store.remove("session.json");
        let job = serde_json::json!({ "worktree": f.worktree });
        f.store.write("job.json", &job.to_string());

        let response = post_with(
            &f.store,
            &FixedRepos(vec![]),
            &request(TARGET, &[]),
            &runner,
            &GitLister,
        );

        assert_eq!(response.status, 404);
        assert!(runner.calls.into_inner().is_empty());
    }

    #[test]
    fn foreign_origin_is_403() {
        let f = fixture();
        let runner = RecordingRunner::new(Ok(()));
        let foreign = request(TARGET, &[("Origin", "http://evil")]);

        let response = post_with(&f.store, &FixedRepos(vec![]), &foreign, &runner, &GitLister);

        assert_eq!(response.status, 403);
        assert!(f.store.reads().is_empty());
        assert!(runner.calls.into_inner().is_empty());
    }

    #[test]
    fn opens_a_path_with_a_folder_as_given() {
        let f = fixture();
        let runner = RecordingRunner::new(Ok(()));

        let target = format!("{TARGET}?file=src%2Fmissing.rs&line=3");
        let response = post_file(&f, &target, &runner);

        assert_eq!(response.status, 204);
        assert_eq!(
            runner.calls.into_inner(),
            [zed(
                &f.worktree,
                &file_arg(&f.worktree, "src/missing.rs", ":3")
            )]
        );
    }

    #[test]
    fn bare_name_uses_the_first_git_match() {
        let f = fixture();
        let files = ["b/Foo.scala", "a/Foo.scala", "a/AFoo.scala"];
        if !track(&f.worktree, &files) {
            eprintln!("skipped: git is missing");
            return;
        }
        let runner = RecordingRunner::new(Ok(()));

        let response = post_file(&f, &format!("{TARGET}?file=Foo.scala&line=7"), &runner);

        assert_eq!(response.status, 204);
        assert_eq!(
            runner.calls.into_inner(),
            [zed(
                &f.worktree,
                &file_arg(&f.worktree, "a/Foo.scala", ":7")
            )]
        );
    }

    #[test]
    fn bare_name_finds_untracked_files_and_skips_ignored_ones() {
        let f = fixture();
        if !track(&f.worktree, &["a/Foo.scala"]) {
            eprintln!("skipped: git is missing");
            return;
        }
        create(&f.worktree, &["b/Foo.scala", "b/Bar.scala", "0/Bar.scala"]);
        fs::write(f.worktree.join(".gitignore"), "0/\n").unwrap();

        for (name, expected) in [("Foo.scala", "a/Foo.scala"), ("Bar.scala", "b/Bar.scala")] {
            let runner = RecordingRunner::new(Ok(()));

            let response = post_file(&f, &format!("{TARGET}?file={name}"), &runner);

            assert_eq!(response.status, 204, "{name}");
            assert_eq!(
                runner.calls.into_inner(),
                [zed(&f.worktree, &file_arg(&f.worktree, expected, ""))],
                "{name}"
            );
        }
    }

    #[test]
    fn bare_name_without_a_match_opens_as_given() {
        let target = format!("{TARGET}?file=Nope.scala");

        let plain = fixture();
        let runner = RecordingRunner::new(Ok(()));

        let response = post_file(&plain, &target, &runner);

        assert_eq!(response.status, 204);
        assert_eq!(
            runner.calls.into_inner(),
            [zed(
                &plain.worktree,
                &file_arg(&plain.worktree, "Nope.scala", "")
            )]
        );

        let f = fixture();
        if !track(&f.worktree, &["a/Foo.scala"]) {
            eprintln!("skipped: git is missing");
            return;
        }
        let runner = RecordingRunner::new(Ok(()));

        let response = post_file(&f, &target, &runner);

        assert_eq!(response.status, 204);
        assert_eq!(
            runner.calls.into_inner(),
            [zed(&f.worktree, &file_arg(&f.worktree, "Nope.scala", ""))]
        );
    }

    #[test]
    fn git_lister_runs_no_fsmonitor_of_the_repo() {
        let f = fixture();
        if !track(&f.worktree, &["a/Foo.scala"]) {
            eprintln!("skipped: git is missing");
            return;
        }
        let outside = f.worktree.parent().unwrap();
        let script = outside.join("marker.sh");
        let marker = outside.join("marker");
        write_program(&script, &format!("touch '{}'\n", marker.display()));
        git(
            &f.worktree,
            &["config", "core.fsmonitor", &script.to_string_lossy()],
        );

        git(&f.worktree, &["status", "--porcelain"]);
        assert!(marker.exists(), "plain git runs the fsmonitor");
        fs::remove_file(&marker).unwrap();

        assert_eq!(GitLister.files(&f.worktree), ["a/Foo.scala"]);
        assert!(!marker.exists());
    }

    #[test]
    fn file_is_404_for_other_tools() {
        let f = fixture();
        let runner = RecordingRunner::new(Ok(()));

        for target in [
            "/api/open/iterm/o/stack/main/a?file=a.rs",
            "/api/open/github/o/stack/main/a?file=a.rs",
        ] {
            let response = post_file(&f, target, &runner);

            assert_eq!(response.status, 404, "{target}");
        }

        assert!(runner.calls.into_inner().is_empty());
    }

    #[test]
    fn bad_line_is_ignored() {
        let f = fixture();

        for line in ["x", "0", "-3"] {
            let runner = RecordingRunner::new(Ok(()));
            let target = format!("{TARGET}?file=a%2Fb.rs&line={line}");

            let response = post_file(&f, &target, &runner);

            assert_eq!(response.status, 204, "{line}");
            assert_eq!(
                runner.calls.into_inner(),
                [zed(&f.worktree, &file_arg(&f.worktree, "a/b.rs", ""))],
                "{line}"
            );
        }
    }

    #[test]
    fn opens_a_configured_worktree() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, linked)) = repo_with_worktree(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let store = FakeStore::default();
        let runner = RecordingRunner::new(Ok(()));
        let repos = FixedRepos(vec![main]);

        let target = open_target("zed", &linked);
        let response = post_with(&store, &repos, &request(&target, &[]), &runner, &GitLister);

        assert_eq!(response.status, 204);
        assert!(store.reads().is_empty());

        let linked = linked.to_string_lossy().into_owned();
        assert_eq!(
            runner.calls.into_inner(),
            [command("open", &["-a", "Zed", linked.as_str()])]
        );
    }

    #[test]
    fn unconfigured_or_missing_path_is_404() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, linked)) = repo_with_worktree(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let runner = RecordingRunner::new(Ok(()));
        let parent = main.parent().unwrap().to_path_buf();
        let repos = FixedRepos(vec![main]);

        for target in [
            "/api/open/zed".to_string(),
            "/api/open/zed?path=".to_string(),
            open_target("zed", &parent),
            open_target("vim", &linked),
        ] {
            let response = post_with(
                &FakeStore::default(),
                &repos,
                &request(&target, &[]),
                &runner,
                &GitLister,
            );

            assert_eq!(response.status, 404, "{target}");
        }

        assert!(runner.calls.into_inner().is_empty());
    }

    #[test]
    fn worktree_open_checks_the_origin() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, linked)) = repo_with_worktree(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let runner = RecordingRunner::new(Ok(()));
        let repos = FixedRepos(vec![main]);
        let foreign = request(&open_target("zed", &linked), &[("Origin", "http://evil")]);

        let response = post_with(&FakeStore::default(), &repos, &foreign, &runner, &GitLister);

        assert_eq!(response.status, 403);
        assert!(runner.calls.into_inner().is_empty());
    }

    #[test]
    fn system_runner_gives_stderr_or_status_on_failure() {
        let run = |script: &str| SystemRunner.run("sh", &strings(&["-c", script]));

        assert_eq!(run("true"), Ok(()));
        assert_eq!(run("echo ' oops ' >&2; exit 1"), Err("oops".to_string()));
        assert_eq!(run("exit 3"), Err("exit status: 3".to_string()));
    }

    #[test]
    fn system_runner_fails_when_the_program_does_not_start() {
        assert!(SystemRunner.run("no-such-program", &[]).is_err());
    }
}
