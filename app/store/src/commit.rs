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

//! Commits the Markdown files of a session to the spec folder of its repo, then archives the session.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::error::StoreError;
use crate::files::{FileRead, Store};
use crate::git::{GitMode, path_with_brew};
use crate::name::{Category, SessionRef};
use crate::sessions::{SESSION_FILE, SessionEntry};

/// The flows whose sessions can be committed.
const FLOWS: [&str; 2] = ["build", "vibe"];

/// Lists, reads and archives the files of a session.
pub trait SessionFiles {
    /// Lists the relative paths of the files in the session `s`.
    fn list_files(&self, s: &SessionRef) -> Result<Vec<String>, StoreError>;

    /// Reads the file at `path` in the session `s`.
    fn read_file(&self, s: &SessionRef, path: &str) -> Result<FileRead, StoreError>;

    /// Sets `archived: true` in the `session.json` of `s`.
    fn archive_session(&self, s: &SessionRef) -> Result<(), StoreError>;
}

/// Runs git in a folder and waits for it to exit.
pub trait Git {
    /// Runs git with the options and the environment of `mode` and `args` in `dir`, giving its stdout, or its trimmed stderr on failure.
    fn git(&self, dir: &Path, mode: GitMode, args: &[&str]) -> Result<String, String>;
}

/// Runs git with `GitMode::command`, with the Homebrew folders last on `PATH`.
pub struct SystemGit;

impl Git for SystemGit {
    fn git(&self, dir: &Path, mode: GitMode, args: &[&str]) -> Result<String, String> {
        let mut command = mode.command();
        command.env("PATH", path_with_brew());

        run_in(command, dir, args)
    }
}

impl SessionFiles for Store {
    fn list_files(&self, s: &SessionRef) -> Result<Vec<String>, StoreError> {
        Store::list_files(self, s)
    }

    fn read_file(&self, s: &SessionRef, path: &str) -> Result<FileRead, StoreError> {
        Store::read_file(self, s, path)
    }

    fn archive_session(&self, s: &SessionRef) -> Result<(), StoreError> {
        Store::archive_session(self, s).map(drop)
    }
}

/// Why a session was not committed and archived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommitError {
    /// The session cannot be committed, and nothing changed.
    Refused(String),
    /// A step failed, and its changes were undone.
    Failed(String),
    /// The files were committed, but the session was not archived.
    NotArchived(String),
}

/// A session to commit: its worktree, the spec folder of its repo and the last segment of its branch.
struct Target {
    worktree: PathBuf,
    spec_dir: String,
    branch: String,
}

/// Whether `entry` is a build or vibe session of a repo that has a spec folder in `spec_dirs`.
pub fn committable(entry: &SessionEntry, spec_dirs: &BTreeMap<String, String>) -> bool {
    let Some(data) = &entry.data else {
        return false;
    };

    let flow = match data.get("flow") {
        None => Some("build"),
        Some(flow) => flow.as_str(),
    };

    entry.category == Category::Session
        && flow.is_some_and(|flow| FLOWS.contains(&flow))
        && spec_dirs.contains_key(&repo_key(&entry.org, &entry.repo))
}

/// The new folder `{date}-{branch}` among the folder names `existing`, and the `(old, new)` names of the folder to rename on a first clash.
pub fn folder_name(
    existing: &[String],
    date: &str,
    branch: &str,
) -> (String, Option<(String, String)>) {
    let base = format!("{date}-{branch}");

    let highest = existing
        .iter()
        .filter_map(|name| counter(name, &base))
        .max();

    match highest {
        Some(highest) => (numbered(&base, highest + 1), None),
        None if existing.contains(&base) => {
            let rename = (base.clone(), numbered(&base, 1));
            (numbered(&base, 2), Some(rename))
        }
        None => (base, None),
    }
}

/// Commits the Markdown files of the session `s` to `{specDir}/{today}-{branch}` in its worktree, archives it, and gives the committed folder.
pub fn commit_and_archive(
    files: &dyn SessionFiles,
    spec_dirs: &BTreeMap<String, String>,
    git: &dyn Git,
    s: &SessionRef,
    today: &str,
) -> Result<String, CommitError> {
    let target = target(files, spec_dirs, git, s)?;
    let markdown = markdown_files(files, s)?;

    let existing = folder_names(&target.worktree.join(&target.spec_dir))?;
    let (name, rename) = folder_name(&existing, today, &target.branch);

    let folder = relative(&target.spec_dir, &name);
    let rename = rename.map(|(old, new)| {
        (
            relative(&target.spec_dir, &old),
            relative(&target.spec_dir, &new),
        )
    });
    let message = format!("docs: add the session files of {}", target.branch);

    if let Some((old, _)) = &rename {
        ensure_unchanged(git, &target.worktree, old)?;
    }

    commit(
        git,
        &target.worktree,
        &folder,
        rename.as_ref(),
        &markdown,
        &message,
    )
    .map_err(CommitError::Failed)?;

    files.archive_session(s).map_err(|error| {
        CommitError::NotArchived(format!(
            "The files were committed, but the session was not archived: {error}"
        ))
    })?;

    Ok(folder)
}

/// The target of the session `s`, or the reason it cannot be committed.
fn target(
    files: &dyn SessionFiles,
    spec_dirs: &BTreeMap<String, String>,
    git: &dyn Git,
    s: &SessionRef,
) -> Result<Target, CommitError> {
    let text = files
        .read_file(s, SESSION_FILE)
        .map_err(|error| CommitError::Failed(error.to_string()))?
        .content;

    let data: Value = serde_json::from_str(&text)
        .map_err(|error| CommitError::Refused(format!("{SESSION_FILE} is not JSON: {error}")))?;

    let key = repo_key(s.org(), s.repo());
    let Some(spec_dir) = spec_dirs.get(&key) else {
        return Err(refused(&format!("{key} has no specDir in its repos entry")));
    };

    let branch = data
        .get("branch")
        .and_then(Value::as_str)
        .map(str::to_string);

    let entry = Category::of(s.session()).map(|category| SessionEntry {
        org: s.org().to_string(),
        repo: s.repo().to_string(),
        branch: s.branch().to_string(),
        session: s.session().to_string(),
        category,
        data: Some(data),
        error: None,
    });

    if !entry.is_some_and(|entry| committable(&entry, spec_dirs)) {
        return Err(refused("Only build and vibe sessions can be committed"));
    }

    let Some(worktree) = worktree(&text) else {
        return Err(refused("The session's worktree folder does not exist"));
    };

    let Some(branch) = branch else {
        return Err(refused("The session has no branch"));
    };

    let head = git
        .git(
            &worktree,
            GitMode::Safe,
            &["rev-parse", "--abbrev-ref", "HEAD"],
        )
        .map_err(CommitError::Refused)?;
    let head = head.trim();

    if head != branch {
        let message = format!(
            "{} has {head} checked out, not {branch}",
            worktree.display()
        );
        return Err(CommitError::Refused(message));
    }

    Ok(Target {
        worktree,
        spec_dir: spec_dir.clone(),
        branch: last_segment(&branch).to_string(),
    })
}

/// The paths and contents of the `.md` files of the session `s`, without dot files.
fn markdown_files(
    files: &dyn SessionFiles,
    s: &SessionRef,
) -> Result<Vec<(String, String)>, CommitError> {
    let failed = |error: StoreError| CommitError::Failed(error.to_string());

    let paths = files.list_files(s).map_err(failed)?;

    paths
        .into_iter()
        .filter(|path| is_markdown(path))
        .map(|path| {
            let file = files.read_file(s, &path).map_err(failed)?;
            Ok((path, file.content))
        })
        .collect()
}

/// Whether `path` names a `.md` file and each of its segments is not empty and does not start with a dot.
fn is_markdown(path: &str) -> bool {
    path.ends_with(".md")
        && path
            .split('/')
            .all(|segment| !segment.is_empty() && !segment.starts_with('.'))
}

/// The names of the folders in `folder`, or none when it does not exist.
fn folder_names(folder: &Path) -> Result<Vec<String>, CommitError> {
    let failed = |error: std::io::Error| {
        CommitError::Failed(format!("Cannot list {}: {error}", folder.display()))
    };

    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(failed(error)),
    };

    let mut names = Vec::new();

    for entry in entries {
        let entry = entry.map_err(failed)?;

        if entry.path().is_dir() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }

    Ok(names)
}

/// Refuses when `folder` has staged, unstaged or untracked changes in `worktree`.
fn ensure_unchanged(git: &dyn Git, worktree: &Path, folder: &str) -> Result<(), CommitError> {
    let args = [
        "status",
        "--porcelain",
        "--untracked-files=all",
        "--",
        folder,
    ];
    let status = git
        .git(worktree, GitMode::Safe, &args)
        .map_err(CommitError::Failed)?;

    if status.trim().is_empty() {
        return Ok(());
    }

    Err(CommitError::Refused(format!(
        "{folder} has uncommitted changes. Commit or discard them first."
    )))
}

/// Renames the folder `rename`, writes `files` under the new `folder` and commits both in `worktree`.
/// On a failure, it undoes the steps that ran and gives the reason.
fn commit(
    git: &dyn Git,
    worktree: &Path,
    folder: &str,
    rename: Option<&(String, String)>,
    files: &[(String, String)],
    message: &str,
) -> Result<(), String> {
    if worktree.join(folder).symlink_metadata().is_ok() {
        return Err(format!("{folder} already exists"));
    }

    if let Some((old, new)) = rename {
        run_git(git, worktree, GitMode::Safe, &["mv", "--", old, new])?;
    }

    let mut commit = vec!["commit", "-q", "-m", message, "--", folder];
    if let Some((old, new)) = rename {
        commit.extend([old.as_str(), new.as_str()]);
    }

    let committed = write(&worktree.join(folder), files)
        .and_then(|()| run_git(git, worktree, GitMode::Safe, &["add", "--", folder]))
        .and_then(|()| run_git(git, worktree, GitMode::NoHooks, &commit));

    let Err(reason) = committed else {
        return Ok(());
    };

    match undo(git, worktree, folder, rename) {
        Ok(()) => Err(reason),
        Err(undo) => Err(format!("{reason}\nCould not undo the changes: {undo}")),
    }
}

/// Unstages and deletes `folder`, then moves the renamed folder of `rename` back, in `worktree`.
fn undo(
    git: &dyn Git,
    worktree: &Path,
    folder: &str,
    rename: Option<&(String, String)>,
) -> Result<(), String> {
    let reset = run_git(git, worktree, GitMode::Safe, &["reset", "-q", "--", folder]);

    let removed = match fs::remove_dir_all(worktree.join(folder)) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(format!("Cannot delete {folder}: {error}"))
        }
        _ => Ok(()),
    };

    let moved = match rename {
        Some((old, new)) => run_git(git, worktree, GitMode::Safe, &["mv", "--", new, old]),
        None => Ok(()),
    };

    reset.and(removed).and(moved)
}

/// Writes each path and content of `files` under `folder`, with its parent folders.
fn write(folder: &Path, files: &[(String, String)]) -> Result<(), String> {
    for (path, content) in files {
        let file = folder.join(path);

        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("Cannot create {}: {error}", parent.display()))?;
        }

        fs::write(&file, content)
            .map_err(|error| format!("Cannot write {}: {error}", file.display()))?;
    }

    Ok(())
}

/// Runs `git args` in `mode` in `worktree` with `git`.
fn run_git(git: &dyn Git, worktree: &Path, mode: GitMode, args: &[&str]) -> Result<(), String> {
    git.git(worktree, mode, args).map(drop)
}

/// Runs `command` with `args` in `dir`, giving its stdout, or its trimmed stderr, exit status or start error on failure.
fn run_in(mut command: Command, dir: &Path, args: &[&str]) -> Result<String, String> {
    let output = command
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|error| error.to_string())?;

    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }

    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if stderr.is_empty() {
        Err(output.status.to_string())
    } else {
        Err(stderr)
    }
}

/// The `worktree` folder named in the session JSON `text`, if it is a string naming an existing folder.
fn worktree(text: &str) -> Option<PathBuf> {
    let session: Value = serde_json::from_str(text).ok()?;

    let worktree = PathBuf::from(session.get("worktree")?.as_str()?);
    worktree.is_dir().then_some(worktree)
}

/// The counter of the folder `name` when it is `{base}-NN`.
fn counter(name: &str, base: &str) -> Option<u32> {
    let digits = name.strip_prefix(base)?.strip_prefix('-')?;

    if digits.len() < 2 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }

    digits.parse().ok()
}

/// The folder name `{base}-NN`.
fn numbered(base: &str, counter: u32) -> String {
    format!("{base}-{counter:02}")
}

/// The path of `name` under `spec_dir`.
fn relative(spec_dir: &str, name: &str) -> String {
    Path::new(spec_dir)
        .join(name)
        .to_string_lossy()
        .into_owned()
}

/// The `repos` key `org/repo`.
fn repo_key(org: &str, repo: &str) -> String {
    format!("{org}/{repo}")
}

/// The last `/`-separated segment of `branch`.
fn last_segment(branch: &str) -> &str {
    branch.rsplit_once('/').map_or(branch, |(_, name)| name)
}

/// The refusal with `reason`.
fn refused(reason: &str) -> CommitError {
    CommitError::Refused(reason.to_string())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde_json::json;

    use super::*;

    const TODAY: &str = "2026-11-27";

    /// Runs git in `mode`, without the user and system git config.
    struct IsolatedGit;

    impl Git for IsolatedGit {
        fn git(&self, dir: &Path, mode: GitMode, args: &[&str]) -> Result<String, String> {
            run_in(isolated(mode.command()), dir, args)
        }
    }

    /// `command` without the user and system git config.
    fn isolated(mut command: Command) -> Command {
        command
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1");
        command
    }

    /// A store holding the files of one session, which counts its archives and fails them when `archive_failure` is set.
    struct SessionStore {
        files: BTreeMap<String, String>,
        archives: Mutex<u32>,
        archive_failure: Option<StoreError>,
    }

    impl SessionStore {
        fn archives(&self) -> u32 {
            *self.archives.lock().unwrap()
        }
    }

    impl SessionFiles for SessionStore {
        fn list_files(&self, _s: &SessionRef) -> Result<Vec<String>, StoreError> {
            Ok(self.files.keys().cloned().collect())
        }

        fn read_file(&self, s: &SessionRef, path: &str) -> Result<FileRead, StoreError> {
            let content = self
                .files
                .get(path)
                .cloned()
                .ok_or_else(|| StoreError::NotFound(format!("{s}/{path} does not exist")))?;

            Ok(FileRead {
                content,
                version: "v1".to_string(),
            })
        }

        fn archive_session(&self, _s: &SessionRef) -> Result<(), StoreError> {
            if let Some(failure) = &self.archive_failure {
                return Err(failure.clone());
            }

            *self.archives.lock().unwrap() += 1;
            Ok(())
        }
    }

    /// A main checkout on `main` and its linked worktree on `o/feature`, each with one commit.
    struct Fixture {
        main: PathBuf,
        worktree: PathBuf,
        _dir: tempfile::TempDir,
    }

    impl Fixture {
        /// A store holding a session with `flow` on the branch `o/feature`, run in the folder `worktree`.
        fn store(&self, flow: &str, worktree: &Path) -> SessionStore {
            let session = json!({ "flow": flow, "branch": "o/feature", "worktree": worktree });

            let files = [
                ("session.json", session.to_string().as_str()),
                ("request.md", "# Request"),
                ("spec.md", "# Spec"),
                ("runs.jsonl", "{}\n"),
                ("round-1/reviews/independent-review.md", "# Review"),
                (".lock", ""),
            ]
            .map(|(path, content)| (path.to_string(), content.to_string()));

            SessionStore {
                files: BTreeMap::from(files),
                archives: Mutex::new(0),
                archive_failure: None,
            }
        }

        /// A store holding a build session run in the linked worktree.
        fn build_store(&self) -> SessionStore {
            self.store("build", &self.worktree)
        }
    }

    /// The fixture in a new temporary folder, or `None` without git.
    fn fixture() -> Option<Fixture> {
        if Command::new("git").arg("--version").output().is_err() {
            return None;
        }

        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        let main = root.join("o/r/main");
        let worktree = root.join("o/r/feature");

        git_out(&root, &["init", "-q", "-b", "main", "o/r/main"]);
        git_out(&main, &["config", "user.name", "t"]);
        git_out(&main, &["config", "user.email", "t@t"]);
        git_out(&main, &["commit", "-q", "--allow-empty", "-m", "init"]);
        git_out(
            &main,
            &["worktree", "add", "-q", "-b", "o/feature", "../feature"],
        );

        Some(Fixture {
            main,
            worktree,
            _dir: dir,
        })
    }

    /// The spec folder `specs` of the repo `o/r`.
    fn spec_dirs() -> BTreeMap<String, String> {
        BTreeMap::from([("o/r".to_string(), "specs".to_string())])
    }

    /// The session the stores hold.
    fn session() -> SessionRef {
        SessionRef::new("o", "r", "feature", "session-20261127-0803-1211ac1").unwrap()
    }

    /// Commits and archives the session of `store` with the spec folders `spec_dirs`.
    fn run(store: &SessionStore, spec_dirs: BTreeMap<String, String>) -> Result<(), CommitError> {
        commit_and_archive(store, &spec_dirs, &IsolatedGit, &session(), TODAY).map(drop)
    }

    /// Runs `git args` in `dir`, without the user and system git config, and gives its stdout.
    fn git_out(dir: &Path, args: &[&str]) -> String {
        run_in(isolated(Command::new("git")), dir, args)
            .unwrap_or_else(|error| panic!("git {args:?}: {error}"))
    }

    /// The commit sha of HEAD in `dir`.
    fn head(dir: &Path) -> String {
        git_out(dir, &["rev-parse", "HEAD"])
    }

    /// The subject of the HEAD commit in `dir`.
    fn subject(dir: &Path) -> String {
        git_out(dir, &["log", "-1", "--format=%s"])
            .trim()
            .to_string()
    }

    /// The `--name-status` lines of the HEAD commit in `dir`, with renames.
    fn changes(dir: &Path) -> Vec<String> {
        let text = git_out(dir, &["show", "--name-status", "--format=", "-M", "HEAD"]);

        text.lines().map(str::to_string).collect()
    }

    /// The output of `git status --porcelain` in `dir`.
    fn status(dir: &Path) -> String {
        git_out(dir, &["status", "--porcelain"])
    }

    /// Writes `content` to `path` under `dir` and commits it.
    fn commit_file(dir: &Path, path: &str, content: &str) {
        let file = dir.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, content).unwrap();

        git_out(dir, &["add", "--", path]);
        git_out(dir, &["commit", "-q", "-m", path]);
    }

    /// Writes the executable shell script `body` to `file`.
    fn write_program(file: &Path, body: &str) {
        use std::os::unix::fs::PermissionsExt;

        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, format!("#!/bin/sh\n{body}")).unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    /// The list entry of the session `id` of `o/r` with the `session.json` content `data`.
    fn entry(id: &str, data: Value) -> SessionEntry {
        SessionEntry {
            org: "o".to_string(),
            repo: "r".to_string(),
            branch: "feature".to_string(),
            session: id.to_string(),
            category: Category::of(id).unwrap(),
            data: Some(data),
            error: None,
        }
    }

    #[test]
    fn system_git_runs_with_the_homebrew_folders_last_on_path() {
        let dir = tempfile::tempdir().unwrap();
        let args = ["-c", "alias.print-path=!printenv PATH", "print-path"];

        let path = SystemGit.git(dir.path(), GitMode::Safe, &args).unwrap();

        assert!(
            path.trim_end()
                .ends_with(":/opt/homebrew/bin:/usr/local/bin"),
            "{path}"
        );
    }

    #[test]
    fn no_clash_has_no_counter() {
        assert_eq!(
            folder_name(&[], TODAY, "commit-specs"),
            ("2026-11-27-commit-specs".to_string(), None)
        );
    }

    #[test]
    fn first_clash_appends_01_to_the_existing_folder() {
        let existing = strings(&["2026-11-27-commit-specs"]);

        assert_eq!(
            folder_name(&existing, TODAY, "commit-specs"),
            (
                "2026-11-27-commit-specs-02".to_string(),
                Some((
                    "2026-11-27-commit-specs".to_string(),
                    "2026-11-27-commit-specs-01".to_string()
                ))
            )
        );
    }

    #[test]
    fn later_clash_takes_the_next_counter() {
        let existing = strings(&["2026-11-27-commit-specs-01", "2026-11-27-commit-specs-02"]);

        assert_eq!(
            folder_name(&existing, TODAY, "commit-specs"),
            ("2026-11-27-commit-specs-03".to_string(), None)
        );
    }

    #[test]
    fn other_dates_and_branches_do_not_clash() {
        let existing = strings(&["2026-11-26-commit-specs", "2026-11-27-other"]);

        assert_eq!(
            folder_name(&existing, TODAY, "commit-specs"),
            ("2026-11-27-commit-specs".to_string(), None)
        );
    }

    #[test]
    fn committable_for_build_and_vibe() {
        for data in [
            json!({ "flow": "build" }),
            json!({ "flow": "vibe" }),
            json!({}),
        ] {
            let entry = entry("session-1", data.clone());

            assert!(committable(&entry, &spec_dirs()), "{data}");
        }
    }

    #[test]
    fn not_committable_otherwise() {
        for flow in ["review", "walk", "lesson"] {
            let entry = entry("session-1", json!({ "flow": flow }));

            assert!(!committable(&entry, &spec_dirs()), "{flow}");
        }

        for id in ["review-1", "walk-1", "lesson-1"] {
            let entry = entry(id, json!({ "flow": "build" }));

            assert!(!committable(&entry, &spec_dirs()), "{id}");
        }

        let entry = entry("session-1", json!({ "flow": "build" }));

        assert!(!committable(&entry, &BTreeMap::new()));
    }

    #[test]
    fn commits_the_markdown_files() {
        let Some(f) = fixture() else {
            eprintln!("skipped: git is missing");
            return;
        };
        let store = f.build_store();

        assert_eq!(run(&store, spec_dirs()), Ok(()));

        assert_eq!(
            subject(&f.worktree),
            "docs: add the session files of feature"
        );
        assert_eq!(
            changes(&f.worktree),
            strings(&[
                "A\tspecs/2026-11-27-feature/request.md",
                "A\tspecs/2026-11-27-feature/round-1/reviews/independent-review.md",
                "A\tspecs/2026-11-27-feature/spec.md",
            ])
        );

        let review = f
            .worktree
            .join("specs/2026-11-27-feature/round-1/reviews/independent-review.md");
        assert_eq!(fs::read_to_string(review).unwrap(), "# Review");

        assert_eq!(status(&f.worktree), "");
        assert_eq!(store.archives(), 1);
    }

    #[test]
    fn gives_the_committed_folder() {
        let Some(f) = fixture() else {
            eprintln!("skipped: git is missing");
            return;
        };
        let store = f.build_store();

        for expected in ["specs/2026-11-27-feature", "specs/2026-11-27-feature-02"] {
            let result = commit_and_archive(&store, &spec_dirs(), &IsolatedGit, &session(), TODAY);

            assert_eq!(result, Ok(expected.to_string()));
        }
    }

    #[test]
    fn first_clash_renames_and_adds() {
        let Some(f) = fixture() else {
            eprintln!("skipped: git is missing");
            return;
        };
        let store = f.build_store();
        commit_file(&f.worktree, "specs/2026-11-27-feature/spec.md", "old spec");

        assert_eq!(run(&store, spec_dirs()), Ok(()));

        assert_eq!(
            changes(&f.worktree),
            strings(&[
                "R100\tspecs/2026-11-27-feature/spec.md\tspecs/2026-11-27-feature-01/spec.md",
                "A\tspecs/2026-11-27-feature-02/request.md",
                "A\tspecs/2026-11-27-feature-02/round-1/reviews/independent-review.md",
                "A\tspecs/2026-11-27-feature-02/spec.md",
            ])
        );
        assert_eq!(status(&f.worktree), "");
        assert_eq!(store.archives(), 1);
    }

    #[test]
    fn later_clash_adds_the_next_counter() {
        let Some(f) = fixture() else {
            eprintln!("skipped: git is missing");
            return;
        };
        let store = f.build_store();
        commit_file(&f.worktree, "specs/2026-11-27-feature-01/spec.md", "first");
        commit_file(&f.worktree, "specs/2026-11-27-feature-02/spec.md", "second");

        assert_eq!(run(&store, spec_dirs()), Ok(()));

        assert_eq!(
            changes(&f.worktree),
            strings(&[
                "A\tspecs/2026-11-27-feature-03/request.md",
                "A\tspecs/2026-11-27-feature-03/round-1/reviews/independent-review.md",
                "A\tspecs/2026-11-27-feature-03/spec.md",
            ])
        );
    }

    #[test]
    fn other_changes_stay_out() {
        let Some(f) = fixture() else {
            eprintln!("skipped: git is missing");
            return;
        };
        let store = f.build_store();
        commit_file(&f.worktree, "staged.txt", "a");
        commit_file(&f.worktree, "unstaged.txt", "b");
        fs::write(f.worktree.join("staged.txt"), "a2").unwrap();
        git_out(&f.worktree, &["add", "staged.txt"]);
        fs::write(f.worktree.join("unstaged.txt"), "b2").unwrap();

        let before = status(&f.worktree);
        assert_eq!(before, "M  staged.txt\n M unstaged.txt\n");

        assert_eq!(run(&store, spec_dirs()), Ok(()));

        let changes = changes(&f.worktree);
        assert_eq!(changes.len(), 3, "{changes:?}");
        assert!(
            changes.iter().all(|change| change.starts_with("A\tspecs/")),
            "{changes:?}"
        );
        assert_eq!(status(&f.worktree), before);
    }

    #[test]
    fn wrong_branch_is_refused() {
        let Some(f) = fixture() else {
            eprintln!("skipped: git is missing");
            return;
        };
        let store = f.store("build", &f.main);
        let before = head(&f.main);

        let result = run(&store, spec_dirs());

        assert!(matches!(result, Err(CommitError::Refused(_))), "{result:?}");
        assert_eq!(head(&f.main), before);
        assert!(!f.main.join("specs").exists());
        assert_eq!(store.archives(), 0);
    }

    #[test]
    fn missing_spec_dir_is_refused() {
        let Some(f) = fixture() else {
            eprintln!("skipped: git is missing");
            return;
        };
        let store = f.build_store();
        let before = head(&f.worktree);

        let result = run(&store, BTreeMap::new());

        assert!(matches!(result, Err(CommitError::Refused(_))), "{result:?}");
        assert_eq!(head(&f.worktree), before);
        assert!(!f.worktree.join("specs").exists());
        assert_eq!(store.archives(), 0);
    }

    #[test]
    fn review_session_is_refused() {
        let Some(f) = fixture() else {
            eprintln!("skipped: git is missing");
            return;
        };
        let store = f.store("review", &f.worktree);

        let result = run(&store, spec_dirs());

        assert!(matches!(result, Err(CommitError::Refused(_))), "{result:?}");
        assert!(!f.worktree.join("specs").exists());
        assert_eq!(store.archives(), 0);
    }

    #[test]
    fn clash_with_uncommitted_changes_is_refused() {
        let Some(f) = fixture() else {
            eprintln!("skipped: git is missing");
            return;
        };
        let store = f.build_store();
        let old = f.worktree.join("specs/2026-11-27-feature");
        commit_file(&f.worktree, "specs/2026-11-27-feature/spec.md", "old spec");
        commit_file(&f.worktree, "specs/2026-11-27-feature/plan.md", "old plan");
        fs::write(old.join("spec.md"), "staged spec").unwrap();
        git_out(&f.worktree, &["add", "specs/2026-11-27-feature/spec.md"]);
        fs::write(old.join("plan.md"), "unstaged plan").unwrap();
        fs::write(old.join("notes.md"), "untracked notes").unwrap();

        let before = (head(&f.worktree), status(&f.worktree));
        assert_eq!(
            before.1,
            " M specs/2026-11-27-feature/plan.md\n\
             M  specs/2026-11-27-feature/spec.md\n\
             ?? specs/2026-11-27-feature/notes.md\n"
        );

        let result = run(&store, spec_dirs());

        assert_eq!(
            result,
            Err(CommitError::Refused(
                "specs/2026-11-27-feature has uncommitted changes. Commit or discard them first."
                    .to_string()
            ))
        );
        assert_eq!((head(&f.worktree), status(&f.worktree)), before);

        for name in ["2026-11-27-feature-01", "2026-11-27-feature-02"] {
            assert!(!f.worktree.join("specs").join(name).exists(), "{name}");
        }

        assert_eq!(store.archives(), 0);
    }

    #[test]
    fn failed_commit_rolls_back() {
        let Some(f) = fixture() else {
            eprintln!("skipped: git is missing");
            return;
        };
        let store = f.build_store();
        commit_file(&f.worktree, "specs/2026-11-27-feature/spec.md", "old spec");
        fs::write(f.worktree.join("notes.txt"), "n").unwrap();
        git_out(&f.worktree, &["add", "notes.txt"]);
        fs::write(f.main.join(".git/refs/heads/o/feature.lock"), "").unwrap();

        let before = (head(&f.worktree), status(&f.worktree));

        let result = run(&store, spec_dirs());

        let Err(CommitError::Failed(reason)) = &result else {
            panic!("{result:?}");
        };
        assert!(reason.contains("o/feature.lock"), "{reason}");

        let old = f.worktree.join("specs/2026-11-27-feature/spec.md");
        assert_eq!(fs::read_to_string(old).unwrap(), "old spec");

        for name in ["2026-11-27-feature-01", "2026-11-27-feature-02"] {
            assert!(!f.worktree.join("specs").join(name).exists(), "{name}");
        }

        assert_eq!((head(&f.worktree), status(&f.worktree)), before);
        assert_eq!(store.archives(), 0);
    }

    #[test]
    fn commit_runs_no_hook_or_fsmonitor_of_the_repo() {
        let Some(f) = fixture() else {
            eprintln!("skipped: git is missing");
            return;
        };
        let store = f.build_store();
        let marker = f.main.join("marker");
        let script = f.main.join(".git/marker.sh");
        let body = format!("touch '{}'\nexit 1\n", marker.display());

        write_program(&script, &body);
        write_program(&f.main.join(".git/hooks/pre-commit"), &body);
        git_out(
            &f.main,
            &["config", "core.fsmonitor", &script.to_string_lossy()],
        );

        let _ = run_in(
            isolated(Command::new("git")),
            &f.worktree,
            &["status", "--porcelain"],
        );
        assert!(marker.exists(), "plain git runs the fsmonitor");
        fs::remove_file(&marker).unwrap();

        assert_eq!(run(&store, spec_dirs()), Ok(()));
        assert!(!marker.exists());

        assert_eq!(
            subject(&f.worktree),
            "docs: add the session files of feature"
        );
    }

    #[test]
    fn archive_failure_keeps_the_commit() {
        let Some(f) = fixture() else {
            eprintln!("skipped: git is missing");
            return;
        };
        let mut store = f.build_store();
        store.archive_failure = Some(StoreError::Io("the disk is full".to_string()));

        let result = run(&store, spec_dirs());

        assert_eq!(
            result,
            Err(CommitError::NotArchived(
                "The files were committed, but the session was not archived: the disk is full"
                    .to_string()
            ))
        );
        assert_eq!(
            subject(&f.worktree),
            "docs: add the session files of feature"
        );
    }
}
