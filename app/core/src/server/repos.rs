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

//! Lists the worktrees of the configured main checkouts with `git worktree list --porcelain`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use jam_factory_store::git::GitMode;
use jam_factory_store::root::{CONFIG_DIR, RepoEntry, resolve_github_user, resolve_repo_entries};
use serde::Serialize;
use serde_json::{Value, json};

use super::stack::read_stack;
use crate::hidden;

/// The length of a short sha.
const SHORT_SHA: usize = 7;

/// The interval between two background PR polls of a repo without `prPollMinutes`.
pub const DEFAULT_POLL: Duration = Duration::from_secs(5 * 60);

/// A source of the configured main checkout paths.
pub trait RepoList: Send + Sync {
    /// The paths of the main checkouts, or the reason they cannot be read.
    fn paths(&self) -> Result<Vec<PathBuf>, String>;

    /// The GitHub user of the config, or the reason it cannot be read.
    fn github_user(&self) -> Result<Option<String>, String> {
        Ok(None)
    }

    /// The GitHub `owner/name` of each local `org/repo` in the config, or the reason they cannot be read.
    fn github_repos(&self) -> Result<BTreeMap<String, String>, String> {
        Ok(BTreeMap::new())
    }

    /// The `specDir` of each local `org/repo` in the config that has one, or the reason they cannot be read.
    fn spec_dirs(&self) -> Result<BTreeMap<String, String>, String> {
        Ok(BTreeMap::new())
    }

    /// The `name` of each local `org/repo` in the config that has one, or the reason they cannot be read.
    fn names(&self) -> Result<BTreeMap<String, String>, String> {
        Ok(BTreeMap::new())
    }

    /// The `prEnabled` of each local `org/repo` in the config, or the reason they cannot be read.
    fn pr_enabled(&self) -> Result<BTreeMap<String, bool>, String> {
        Ok(BTreeMap::new())
    }

    /// The file that keeps the watches, or `None` to keep them in memory only.
    fn watches_file(&self) -> Option<PathBuf> {
        None
    }

    /// The PR poll interval of each main checkout, `None` when polling is off, or the reason they cannot be read.
    fn poll_intervals(&self) -> Result<BTreeMap<PathBuf, Option<Duration>>, String> {
        let paths = self.paths()?;

        Ok(paths
            .into_iter()
            .map(|path| (path, Some(DEFAULT_POLL)))
            .collect())
    }

    /// The file that keeps the seen and new PRs, or `None` to keep them in memory only.
    fn pr_news_file(&self) -> Option<PathBuf> {
        None
    }

    /// The main checkouts of the repos hidden in Jam Board, or the reason they cannot be read.
    fn hidden(&self) -> Result<BTreeSet<PathBuf>, String> {
        Ok(BTreeSet::new())
    }
}

/// The `repos` entries and the GitHub user of `~/.jam-factory/config.json` under `home`, read again on every call.
pub struct ConfigRepos {
    pub home: PathBuf,
}

impl ConfigRepos {
    /// The `repos` entries of the config, or the reason they cannot be read.
    fn entries(&self) -> Result<Vec<RepoEntry>, String> {
        resolve_repo_entries(&self.home).map_err(|error| error.to_string())
    }
}

impl RepoList for ConfigRepos {
    fn paths(&self) -> Result<Vec<PathBuf>, String> {
        let entries = self.entries()?;

        Ok(entries.into_iter().map(|entry| entry.location).collect())
    }

    fn github_user(&self) -> Result<Option<String>, String> {
        resolve_github_user(&self.home).map_err(|error| error.to_string())
    }

    fn github_repos(&self) -> Result<BTreeMap<String, String>, String> {
        let entries = self.entries()?;

        Ok(entries
            .into_iter()
            .map(|entry| (entry.key, entry.github))
            .collect())
    }

    fn spec_dirs(&self) -> Result<BTreeMap<String, String>, String> {
        let entries = self.entries()?;

        Ok(entries
            .into_iter()
            .filter_map(|entry| Some((entry.key, entry.spec_dir?)))
            .collect())
    }

    fn names(&self) -> Result<BTreeMap<String, String>, String> {
        let entries = self.entries()?;

        Ok(entries
            .into_iter()
            .filter_map(|entry| Some((entry.key, entry.name?)))
            .collect())
    }

    fn pr_enabled(&self) -> Result<BTreeMap<String, bool>, String> {
        let entries = self.entries()?;

        Ok(entries
            .into_iter()
            .map(|entry| (entry.key, entry.pr_enabled))
            .collect())
    }

    fn watches_file(&self) -> Option<PathBuf> {
        Some(self.home.join(CONFIG_DIR).join("watches.json"))
    }

    fn poll_intervals(&self) -> Result<BTreeMap<PathBuf, Option<Duration>>, String> {
        let entries = self.entries()?;

        Ok(entries
            .into_iter()
            .map(|entry| (entry.location, poll_interval(entry.pr_poll_minutes)))
            .collect())
    }

    fn pr_news_file(&self) -> Option<PathBuf> {
        Some(self.home.join(CONFIG_DIR).join("pr-news.json"))
    }

    fn hidden(&self) -> Result<BTreeSet<PathBuf>, String> {
        let content = hidden::read(&hidden::file(&self.home))?;

        Ok(content.repos.into_iter().map(PathBuf::from).collect())
    }
}

/// The interval of `minutes` between two PR polls: `DEFAULT_POLL` without `minutes`, `None` for zero or less.
fn poll_interval(minutes: Option<i64>) -> Option<Duration> {
    let Some(minutes) = minutes else {
        return Some(DEFAULT_POLL);
    };

    u64::try_from(minutes)
        .ok()
        .filter(|&minutes| minutes > 0)
        .map(|minutes| Duration::from_secs(minutes.saturating_mul(60)))
}

/// A fixed list of main checkout paths.
pub struct FixedRepos(pub Vec<PathBuf>);

impl RepoList for FixedRepos {
    fn paths(&self) -> Result<Vec<PathBuf>, String> {
        Ok(self.0.clone())
    }
}

/// A worktree with its branch, or with its short sha when its HEAD is detached.
#[derive(Debug, PartialEq, Serialize)]
pub struct Worktree {
    pub path: String,
    pub branch: Option<String>,
    pub head: Option<String>,
    /// The parent its stack file names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
}

/// A main checkout with its branch and its linked worktrees, or with the reason they cannot be listed.
#[derive(Debug, PartialEq, Serialize)]
pub struct Repo {
    pub org: String,
    pub repo: String,
    pub github: String,
    pub name: Option<String>,
    #[serde(rename = "prEnabled")]
    pub pr_enabled: bool,
    pub path: String,
    pub branch: Option<String>,
    pub error: Option<String>,
    pub worktrees: Vec<Worktree>,
}

/// The linked worktrees in the output of `git worktree list --porcelain`: every entry after the first.
pub fn parse_porcelain(text: &str) -> Vec<Worktree> {
    text.split("\n\n").skip(1).filter_map(parse_entry).collect()
}

/// The branch of the first entry in the output of `git worktree list --porcelain`, without `refs/heads/`.
pub fn parse_main_branch(text: &str) -> Option<String> {
    let entry = text.split("\n\n").next()?;

    parse_entry(entry)?.branch
}

/// The worktree of one porcelain entry, or `None` for a bare or empty entry.
fn parse_entry(entry: &str) -> Option<Worktree> {
    let mut path = None;
    let mut head = None;
    let mut branch = None;

    for line in entry.lines() {
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));

        match key {
            "worktree" => path = Some(value),
            "HEAD" => head = Some(value),
            "branch" => branch = Some(value.strip_prefix("refs/heads/").unwrap_or(value)),
            "bare" => return None,
            _ => {}
        }
    }

    let head = match branch {
        Some(_) => None,
        None => head.map(|head| head.chars().take(SHORT_SHA).collect()),
    };

    Some(Worktree {
        path: path?.to_string(),
        branch: branch.map(str::to_string),
        head,
        parent: None,
    })
}

/// The main checkouts at `paths`, in order, each with its worktrees or the reason they cannot be listed.
pub fn list(paths: &[PathBuf]) -> Vec<Repo> {
    paths.iter().map(|path| repo(path)).collect()
}

/// The main checkout at `path`.
fn repo(path: &Path) -> Repo {
    let (org, repo) = names(path);

    let (error, branch, worktrees) = match worktrees(path) {
        Ok((branch, worktrees)) => (None, branch, worktrees),
        Err(reason) => (Some(reason), None, Vec::new()),
    };

    Repo {
        github: format!("{org}/{repo}"),
        name: None,
        pr_enabled: true,
        org,
        repo,
        path: path.display().to_string(),
        branch,
        error,
        worktrees,
    }
}

/// The org and the repo of the main checkout at `path`: the names of its grandparent and parent folders.
fn names(path: &Path) -> (String, String) {
    let name = |folder: Option<&Path>| {
        folder
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    };

    let parent = path.parent();

    (name(parent.and_then(Path::parent)), name(parent))
}

/// The main branch and the linked worktrees that `git worktree list --porcelain` gives in the folder `path`, each with its parent.
fn worktrees(path: &Path) -> Result<(Option<String>, Vec<Worktree>), String> {
    if !path.is_dir() {
        return Err(format!("{} is not a folder", path.display()));
    }

    let output = GitMode::Safe
        .command()
        .arg("-C")
        .arg(path)
        .args(["worktree", "list", "--porcelain"])
        .output()
        .map_err(|error| format!("Cannot run git: {error}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stderr = stderr.trim();

        return Err(if stderr.is_empty() {
            format!("git worktree list failed: {}", output.status)
        } else {
            stderr.to_string()
        });
    }

    let text = String::from_utf8_lossy(&output.stdout);

    let mut worktrees = parse_porcelain(&text);

    for worktree in &mut worktrees {
        worktree.parent = read_stack(Path::new(&worktree.path)).map(|stack| stack.parent);
    }

    Ok((parse_main_branch(&text), worktrees))
}

/// Whether `path` is a linked worktree path of one of the main checkouts of `repos`.
pub fn is_worktree(repos: &dyn RepoList, path: &Path) -> bool {
    let Ok(paths) = repos.paths() else {
        return false;
    };

    list(&paths)
        .iter()
        .flat_map(|repo| &repo.worktrees)
        .any(|worktree| Path::new(&worktree.path) == path)
}

/// The configured main checkout of `repos` at `path`, listed with its worktrees.
pub fn find_main(repos: &dyn RepoList, path: &Path) -> Option<Repo> {
    let paths = repos.paths().ok()?;

    paths
        .iter()
        .find(|main| main.as_path() == path)
        .map(|main| repo(main))
}

/// The main checkouts of `repos` that the background GitHub polls read: all but the hidden ones without a linked worktree.
/// Unreadable hidden repos count as shown.
pub fn polled_paths(repos: &dyn RepoList) -> Result<Vec<PathBuf>, String> {
    let paths = repos.paths()?;
    let hidden = repos.hidden().unwrap_or_default();

    Ok(paths
        .into_iter()
        .filter(|path| !hidden.contains(path) || has_worktrees(path))
        .collect())
}

/// Whether the main checkout at `path` has a linked worktree.
fn has_worktrees(path: &Path) -> bool {
    worktrees(path).is_ok_and(|(_, worktrees)| !worktrees.is_empty())
}

/// The main checkouts of `repos` with their GitHub names, their names and their PR settings, as `{"error": null | "<config error>", "repos": [...]}`.
pub fn repos_json(repos: &dyn RepoList) -> Value {
    let listed = repos.paths().and_then(|paths| {
        let github = repos.github_repos()?;
        let names = repos.names()?;
        let pr_enabled = repos.pr_enabled()?;

        Ok(with_config(list(&paths), &github, &names, &pr_enabled))
    });

    match listed {
        Ok(listed) => json!({ "error": null, "repos": listed }),
        Err(error) => json!({ "error": error, "repos": [] }),
    }
}

/// The repos `listed`, each with the GitHub name that `github`, the name that `names` and the PR setting that `pr_enabled` give its local `org/repo`, if any.
fn with_config(
    mut listed: Vec<Repo>,
    github: &BTreeMap<String, String>,
    names: &BTreeMap<String, String>,
    pr_enabled: &BTreeMap<String, bool>,
) -> Vec<Repo> {
    for repo in &mut listed {
        let key = format!("{}/{}", repo.org, repo.repo);

        if let Some(name) = github.get(&key) {
            repo.github = name.clone();
        }

        repo.name = names.get(&key).cloned();
        repo.pr_enabled = pr_enabled.get(&key).copied().unwrap_or(true);
    }

    listed
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::{Command, Stdio};

    use super::*;

    /// A repo list whose config cannot be read.
    struct BrokenRepos;

    impl RepoList for BrokenRepos {
        fn paths(&self) -> Result<Vec<PathBuf>, String> {
            Err("x".to_string())
        }
    }

    /// A repo list with fixed paths, a fixed GitHub map and a fixed name map.
    struct MappedRepos {
        paths: Vec<PathBuf>,
        github: Result<BTreeMap<String, String>, String>,
        names: Result<BTreeMap<String, String>, String>,
    }

    impl RepoList for MappedRepos {
        fn paths(&self) -> Result<Vec<PathBuf>, String> {
            Ok(self.paths.clone())
        }

        fn github_repos(&self) -> Result<BTreeMap<String, String>, String> {
            self.github.clone()
        }

        fn names(&self) -> Result<BTreeMap<String, String>, String> {
            self.names.clone()
        }
    }

    /// A repo list with fixed paths and fixed hidden repos.
    struct HiddenRepos {
        paths: Vec<PathBuf>,
        hidden: Result<BTreeSet<PathBuf>, String>,
    }

    impl RepoList for HiddenRepos {
        fn paths(&self) -> Result<Vec<PathBuf>, String> {
            Ok(self.paths.clone())
        }

        fn hidden(&self) -> Result<BTreeSet<PathBuf>, String> {
            self.hidden.clone()
        }
    }

    fn worktree(path: &str, branch: Option<&str>, head: Option<&str>) -> Worktree {
        Worktree {
            path: path.to_string(),
            branch: branch.map(str::to_string),
            head: head.map(str::to_string),
            parent: None,
        }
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

    /// The canonical main checkout `o/r/main` under `dir` and its linked worktree `o/r/feature x`, or `None` without git.
    fn repo_with_worktree(dir: &Path) -> Option<(PathBuf, PathBuf)> {
        if Command::new("git").arg("--version").output().is_err() {
            return None;
        }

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

        Some((main, linked))
    }

    #[test]
    fn parses_branches_and_detached_heads() {
        let text = "worktree /a\nHEAD 1234567890abcdef\nbranch refs/heads/main\n\n\
                    worktree /b\nHEAD 1234567890abcdef\ndetached\n\n\
                    worktree /c\nHEAD abcdef1234567890\nbranch refs/heads/old\n\
                    prunable gitdir file points to non-existent location\n";

        assert_eq!(
            parse_porcelain(text),
            vec![
                worktree("/b", None, Some("1234567")),
                worktree("/c", Some("old"), None),
            ]
        );
    }

    #[test]
    fn skips_the_main_entry_bare_or_not() {
        let bare = "worktree /bare\nbare\n\n\
                    worktree /a\nHEAD 1234567890abcdef\nbranch refs/heads/main\n\n";
        let main = "worktree /main\nHEAD 1234567890abcdef\nbranch refs/heads/main\n\n";

        assert_eq!(
            parse_porcelain(bare),
            vec![worktree("/a", Some("main"), None)]
        );
        assert_eq!(parse_porcelain(main), vec![]);
    }

    #[test]
    fn parses_the_main_branch() {
        let main = "worktree /a\nHEAD 1234567890abcdef\nbranch refs/heads/main\n\n\
                    worktree /b\nHEAD 1234567890abcdef\nbranch refs/heads/feature\n";
        let detached = "worktree /a\nHEAD 1234567890abcdef\ndetached\n\n\
                        worktree /b\nHEAD 1234567890abcdef\nbranch refs/heads/feature\n";
        let bare = "worktree /bare\nbare\n\n\
                    worktree /a\nHEAD 1234567890abcdef\nbranch refs/heads/main\n";

        assert_eq!(parse_main_branch(main), Some("main".to_string()));
        assert_eq!(parse_main_branch(detached), None);
        assert_eq!(parse_main_branch(bare), None);
    }

    #[test]
    fn names_org_and_repo_from_the_path() {
        let (org, repo) = names(Path::new("/s/acme/foo/main"));

        assert_eq!(org, "acme");
        assert_eq!(repo, "foo");
    }

    #[test]
    fn lists_a_repo_with_its_local_github_name() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, linked)) = repo_with_worktree(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };

        let repos = list(std::slice::from_ref(&main));

        assert_eq!(
            repos,
            vec![Repo {
                org: "o".to_string(),
                repo: "r".to_string(),
                github: "o/r".to_string(),
                name: None,
                pr_enabled: true,
                path: main.display().to_string(),
                branch: Some("main".to_string()),
                error: None,
                worktrees: vec![worktree(
                    &linked.display().to_string(),
                    Some("feature"),
                    None
                )],
            }]
        );
    }

    #[test]
    fn missing_or_non_git_path_is_an_error_entry() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        let empty = dir.path().join("empty");
        fs::create_dir(&empty).unwrap();

        let repos = list(&[missing, empty]);

        assert_eq!(repos.len(), 2);

        for repo in repos {
            assert!(repo.error.is_some(), "{}", repo.path);
            assert!(repo.branch.is_none(), "{}", repo.path);
            assert!(repo.worktrees.is_empty(), "{}", repo.path);
        }
    }

    #[test]
    fn is_worktree_accepts_only_listed_paths() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, linked)) = repo_with_worktree(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };

        let parent = main.parent().unwrap().to_path_buf();
        let sibling = parent.join("sibling");
        let sub = main.join("sub");
        fs::create_dir(&sibling).unwrap();
        fs::create_dir(&sub).unwrap();

        let repos = FixedRepos(vec![main.clone()]);

        assert!(is_worktree(&repos, &linked));

        for path in [main, parent, sibling, sub] {
            assert!(!is_worktree(&repos, &path), "{}", path.display());
        }
    }

    #[test]
    fn find_main_matches_only_configured_paths() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, linked)) = repo_with_worktree(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };

        let parent = main.parent().unwrap().to_path_buf();
        let sibling = parent.join("sibling");
        let repos = FixedRepos(vec![main.clone()]);

        assert_eq!(find_main(&repos, &main), Some(repo(&main)));

        for path in [linked, parent, sibling] {
            assert_eq!(find_main(&repos, &path), None, "{}", path.display());
        }
    }

    #[test]
    fn config_repos_re_reads_the_file() {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join(".jam-factory").join("config.json");
        fs::create_dir_all(config.parent().unwrap()).unwrap();

        let repos = ConfigRepos {
            home: home.path().to_path_buf(),
        };

        fs::write(&config, r#"{"repos": {}}"#).unwrap();
        assert_eq!(repos.paths(), Ok(vec![]));

        fs::write(
            &config,
            r#"{"repos": {"x/y": {"location": "/q/x/y/main"}}}"#,
        )
        .unwrap();
        assert_eq!(repos.paths(), Ok(vec![PathBuf::from("/q/x/y/main")]));
    }

    #[test]
    fn config_repos_maps_github_spec_dirs_and_names() {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join(".jam-factory").join("config.json");
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        fs::write(
            &config,
            r#"{"repos": {"x/y": {"location": "/q/x/y/main", "github": "o/n", "specDir": "specs", "name": "Why"}, "a/b": {"location": "/q/a/b/main"}}}"#,
        )
        .unwrap();

        let repos = ConfigRepos {
            home: home.path().to_path_buf(),
        };

        assert_eq!(
            repos.github_repos(),
            Ok(BTreeMap::from([
                ("a/b".to_string(), "a/b".to_string()),
                ("x/y".to_string(), "o/n".to_string()),
            ]))
        );
        assert_eq!(
            repos.spec_dirs(),
            Ok(BTreeMap::from([("x/y".to_string(), "specs".to_string())]))
        );
        assert_eq!(
            repos.names(),
            Ok(BTreeMap::from([("x/y".to_string(), "Why".to_string())]))
        );
    }

    #[test]
    fn config_repos_maps_pr_enabled_with_its_default() {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join(".jam-factory").join("config.json");
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        fs::write(
            &config,
            r#"{"repos": {"x/y": {"location": "/q/x/y/main", "prEnabled": false}, "a/b": {"location": "/q/a/b/main"}}}"#,
        )
        .unwrap();

        let repos = ConfigRepos {
            home: home.path().to_path_buf(),
        };

        assert_eq!(
            repos.pr_enabled(),
            Ok(BTreeMap::from([
                ("a/b".to_string(), true),
                ("x/y".to_string(), false),
            ]))
        );
    }

    #[test]
    fn config_repos_keeps_the_watches_in_the_config_dir() {
        let home = PathBuf::from("/h");
        let repos = ConfigRepos { home: home.clone() };

        assert_eq!(
            repos.watches_file(),
            Some(home.join(".jam-factory").join("watches.json"))
        );
        assert_eq!(FixedRepos(vec![]).watches_file(), None);
    }

    #[test]
    fn config_repos_keeps_the_pr_news_in_the_config_dir() {
        let home = PathBuf::from("/h");
        let repos = ConfigRepos { home: home.clone() };

        assert_eq!(
            repos.pr_news_file(),
            Some(home.join(".jam-factory").join("pr-news.json"))
        );
        assert_eq!(FixedRepos(vec![]).pr_news_file(), None);
    }

    #[test]
    fn config_repos_reads_the_hidden_repos() {
        let home = tempfile::tempdir().unwrap();
        let repos = ConfigRepos {
            home: home.path().to_path_buf(),
        };

        assert_eq!(repos.hidden(), Ok(BTreeSet::new()));

        let file = hidden::file(home.path());
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, r#"{"worktrees": ["/w/a"], "repos": ["/x/y/main"]}"#).unwrap();

        assert_eq!(
            repos.hidden(),
            Ok(BTreeSet::from([PathBuf::from("/x/y/main")]))
        );

        fs::write(&file, "not json").unwrap();

        assert!(repos.hidden().is_err());
    }

    #[test]
    fn only_a_hidden_repo_without_worktrees_is_not_polled() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, linked)) = repo_with_worktree(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };
        let shown = PathBuf::from("/x/y/main");

        let mut repos = HiddenRepos {
            paths: vec![main.clone(), shown.clone()],
            hidden: Ok(BTreeSet::from([main.clone()])),
        };

        assert_eq!(
            polled_paths(&repos),
            Ok(vec![main.clone(), shown.clone()]),
            "the hidden repo has a worktree"
        );

        git(
            &main,
            &["worktree", "remove", "--force", linked.to_str().unwrap()],
        );

        assert_eq!(polled_paths(&repos), Ok(vec![shown.clone()]));

        repos.hidden = Err("bad".to_string());

        assert_eq!(polled_paths(&repos), Ok(vec![main, shown]));
    }

    #[test]
    fn poll_intervals_map_minutes_to_durations() {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join(".jam-factory").join("config.json");
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        fs::write(
            &config,
            r#"{"repos": {
                "a/b": {"location": "/q/a/b/main", "prPollMinutes": 10},
                "c/d": {"location": "/q/c/d/main"},
                "e/f": {"location": "/q/e/f/main", "prPollMinutes": 0},
                "g/h": {"location": "/q/g/h/main", "prPollMinutes": -3}
            }}"#,
        )
        .unwrap();

        let repos = ConfigRepos {
            home: home.path().to_path_buf(),
        };

        assert_eq!(
            repos.poll_intervals(),
            Ok(BTreeMap::from([
                (PathBuf::from("/q/a/b/main"), Some(Duration::from_secs(600))),
                (PathBuf::from("/q/c/d/main"), Some(DEFAULT_POLL)),
                (PathBuf::from("/q/e/f/main"), None),
                (PathBuf::from("/q/g/h/main"), None),
            ]))
        );
    }

    #[test]
    fn fixed_repos_poll_every_path_at_the_default() {
        let repos = FixedRepos(vec![PathBuf::from("/x/y/main")]);

        assert_eq!(
            repos.poll_intervals(),
            Ok(BTreeMap::from([(
                PathBuf::from("/x/y/main"),
                Some(DEFAULT_POLL)
            )]))
        );
    }

    #[test]
    fn an_old_repos_list_is_a_top_level_error() {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join(".jam-factory").join("config.json");
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        fs::write(&config, r#"{"repos": ["/x/y/main"]}"#).unwrap();

        let repos = ConfigRepos {
            home: home.path().to_path_buf(),
        };

        let listed = repos_json(&repos);

        assert_eq!(listed["repos"], json!([]));
        assert!(
            listed["error"]
                .as_str()
                .unwrap()
                .contains("repos is a list; use an object keyed by org/repo"),
            "{listed}"
        );
    }

    #[test]
    fn bad_config_gives_a_top_level_error() {
        assert_eq!(
            repos_json(&BrokenRepos),
            json!({ "error": "x", "repos": [] })
        );
    }

    #[test]
    fn repos_json_maps_github_names_and_names() {
        let dir = tempfile::tempdir().unwrap();
        let Some((main, _)) = repo_with_worktree(dir.path()) else {
            eprintln!("skipped: git is missing");
            return;
        };

        let repos = MappedRepos {
            paths: vec![main],
            github: Ok(BTreeMap::from([
                ("o/r".to_string(), "gh-o/gh-r".to_string()),
                ("x/y".to_string(), "a/b".to_string()),
            ])),
            names: Ok(BTreeMap::from([("o/r".to_string(), "Our".to_string())])),
        };

        let listed = repos_json(&repos);

        assert_eq!(listed["repos"][0]["github"], "gh-o/gh-r");
        assert_eq!(listed["repos"][0]["name"], "Our");
    }

    #[test]
    fn a_repo_without_a_name_has_a_null_name() {
        let repos = MappedRepos {
            paths: vec![PathBuf::from("/x/y/main")],
            github: Ok(BTreeMap::new()),
            names: Ok(BTreeMap::new()),
        };

        assert_eq!(repos_json(&repos)["repos"][0]["name"], Value::Null);
    }

    #[test]
    fn repos_json_lists_pr_enabled() {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join(".jam-factory").join("config.json");
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        fs::write(
            &config,
            r#"{"repos": {"x/y": {"location": "/q/x/y/main", "prEnabled": false}, "a/b": {"location": "/q/a/b/main"}}}"#,
        )
        .unwrap();

        let repos = ConfigRepos {
            home: home.path().to_path_buf(),
        };

        let listed = repos_json(&repos);
        let pr_enabled = |org: &str| {
            let repo = listed["repos"]
                .as_array()
                .unwrap()
                .iter()
                .find(|repo| repo["org"] == org)
                .unwrap();

            repo["prEnabled"].clone()
        };

        assert_eq!(pr_enabled("x"), false);
        assert_eq!(pr_enabled("a"), true);
    }

    #[test]
    fn a_repo_without_an_entry_is_pr_enabled() {
        let repos = FixedRepos(vec![PathBuf::from("/x/y/main")]);

        assert_eq!(repos_json(&repos)["repos"][0]["prEnabled"], true);
    }

    #[test]
    fn a_bad_github_map_is_a_top_level_error() {
        let repos = MappedRepos {
            paths: vec![PathBuf::from("/x/y/main")],
            github: Err("bad".to_string()),
            names: Ok(BTreeMap::new()),
        };

        assert_eq!(repos_json(&repos), json!({ "error": "bad", "repos": [] }));
    }
}
