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

//! Gives and caches the GitHub name, version and open PR count of a configured main checkout with `gh`.
//! Routes: `GET /api/repos/github?path=<main checkout>` and `GET /api/repos/github/cached?path=<main checkout>`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use jam_factory_store::git::GitMode;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::api::{json_response, segments};
use super::http::Response;
use super::prs::{self, PrCache, Runner, SystemRunner, configured_main};
use super::repos::{Repo, RepoList, polled_paths};

/// The GraphQL query for the name, the latest release tag and the newest tag of a repository.
const QUERY: &str = "query($owner: String!, $name: String!) { repository(owner: $owner, name: $name) { name latestRelease { tagName } refs(refPrefix: \"refs/tags/\", first: 1, orderBy: {field: TAG_COMMIT_DATE, direction: DESC}) { nodes { name } } } }";

/// The GitHub data the server fetched since it started.
pub static CACHE: LazyLock<GithubCache> = LazyLock::new(GithubCache::default);

/// The GitHub data of a main checkout.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoGithub {
    pub name: Option<String>,
    pub version: Option<String>,
    pub prs: Option<usize>,
    pub error: Option<String>,
    pub fetched_at: String,
}

/// The last GitHub data of each main checkout, by its path.
#[derive(Default)]
pub struct GithubCache {
    replies: Mutex<HashMap<String, RepoGithub>>,
}

impl GithubCache {
    /// The cached GitHub data of the main checkout `main`, or `None` before its first fetch.
    pub fn get(&self, main: &str) -> Option<RepoGithub> {
        self.replies().get(main).cloned()
    }

    /// Caches `reply` as the GitHub data of the main checkout `main`.
    pub fn store(&self, main: &str, reply: &RepoGithub) {
        self.replies().insert(main.to_string(), reply.clone());
    }

    fn replies(&self) -> MutexGuard<'_, HashMap<String, RepoGithub>> {
        self.replies.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The output of `gh api graphql` for `QUERY`.
#[derive(Deserialize)]
struct InfoReply {
    data: InfoData,
}

/// The `data` of the GraphQL reply.
#[derive(Deserialize)]
struct InfoData {
    repository: Repository,
}

/// The repository in the GraphQL reply.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    name: String,
    latest_release: Option<Release>,
    refs: Option<Refs>,
}

/// The latest release of a repository.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Release {
    tag_name: String,
}

/// The tags of a repository, the newest first.
#[derive(Deserialize)]
struct Refs {
    nodes: Vec<Tag>,
}

/// A tag of a repository.
#[derive(Deserialize)]
struct Tag {
    name: String,
}

/// The name and the version in the GraphQL reply `json`: the latest release tag, else the newest tag, else `None`.
pub fn parse_info(json: &str) -> Result<(Option<String>, Option<String>), String> {
    let reply: InfoReply = serde_json::from_str(json)
        .map_err(|error| format!("Cannot parse the gh api graphql output: {error}"))?;

    let repository = reply.data.repository;

    let release = repository.latest_release.map(|release| release.tag_name);
    let tag = repository
        .refs
        .and_then(|refs| refs.nodes.into_iter().next())
        .map(|tag| tag.name);

    Ok((Some(repository.name), release.or(tag)))
}

/// Answers `GET /api/repos/github` and `GET /api/repos/github/cached` with `repos`.
pub fn get(repos: &dyn RepoList, target: &str) -> Response {
    let runner = SystemRunner { bin: None };

    get_with(repos, target, &runner, &prs::CACHE, &CACHE, &utc_now)
}

/// Answers `GET /api/repos/github` and `GET /api/repos/github/cached` with `repos`, running `gh` with `runner`,
/// listing PRs into `prs`, caching in `cache` and timing with `now`.
pub fn get_with(
    repos: &dyn RepoList,
    target: &str,
    runner: &dyn Runner,
    prs: &PrCache,
    cache: &GithubCache,
    now: &dyn Fn() -> String,
) -> Response {
    let Some(main) = configured_main(repos, target) else {
        return Response::error(404);
    };

    match segments(target)[..] {
        ["", "api", "repos", "github"] => {
            let user = repos.github_user().ok().flatten();
            let reply = fetch(&main, user.as_deref(), runner, prs, cache, now);

            json_response(&json!(reply))
        }
        ["", "api", "repos", "github", "cached"] => json_response(&json!(cache.get(&main.path))),
        _ => Response::error(404),
    }
}

/// Fetches and caches the GitHub data of each main checkout in the `polled_paths` of `repos` with a cached PR listing in `prs`.
/// Counts the PRs of the cached listing and never runs `gh pr list`.
pub fn poll(
    repos: &dyn RepoList,
    runner: &dyn Runner,
    prs: &PrCache,
    cache: &GithubCache,
    now: &dyn Fn() -> String,
) {
    let Ok(paths) = polled_paths(repos) else {
        return;
    };

    for path in paths {
        let main = path.display().to_string();

        let Some(listed) = prs.list(&main) else {
            continue;
        };

        fetch_with(&main, runner, cache, now, || Ok(listed.len()));
    }
}

/// Fetches and caches the GitHub data of `main`, listing its PRs with `gh pr list`.
/// `user` is the GitHub user whose review requests count.
fn fetch(
    main: &Repo,
    user: Option<&str>,
    runner: &dyn Runner,
    prs: &PrCache,
    cache: &GithubCache,
    now: &dyn Fn() -> String,
) -> RepoGithub {
    fetch_with(&main.path, runner, cache, now, || {
        prs::list_prs(main, user, runner, prs).map(|listed| listed.len())
    })
}

/// Fetches and caches the GitHub data of the main checkout `main`, with its PR count from `count`.
/// Keeps the cached value of each part whose call fails. A checkout without a git remote gets null data and no error.
fn fetch_with(
    main: &str,
    runner: &dyn Runner,
    cache: &GithubCache,
    now: &dyn Fn() -> String,
    count: impl FnOnce() -> Result<usize, String>,
) -> RepoGithub {
    if !has_remote(Path::new(main), runner) {
        let reply = RepoGithub {
            name: None,
            version: None,
            prs: None,
            error: None,
            fetched_at: now(),
        };

        cache.store(main, &reply);

        return reply;
    }

    let last = cache.get(main);
    let mut errors = Vec::new();

    let (name, version) = match repo_info(Path::new(main), runner) {
        Ok(info) => info,
        Err(error) => {
            errors.push(error);
            last.as_ref().map_or((None, None), |last| {
                (last.name.clone(), last.version.clone())
            })
        }
    };

    let count = match count() {
        Ok(count) => Some(count),
        Err(error) => {
            errors.push(error);
            last.as_ref().and_then(|last| last.prs)
        }
    };

    let reply = RepoGithub {
        name,
        version,
        prs: count,
        error: (!errors.is_empty()).then(|| errors.join("; ")),
        fetched_at: now(),
    };

    cache.store(main, &reply);

    reply
}

/// Whether the checkout `dir` has a git remote. A failed `git remote` counts as having one.
fn has_remote(dir: &Path, runner: &dyn Runner) -> bool {
    runner
        .git(dir, GitMode::Safe, &["remote"])
        .map_or(true, |remotes| !remotes.trim().is_empty())
}

/// The name and the version of the repository of the checkout `dir`, from one `gh api graphql` query.
fn repo_info(dir: &Path, runner: &dyn Runner) -> Result<(Option<String>, Option<String>), String> {
    let query = format!("query={QUERY}");
    let args = [
        "api",
        "graphql",
        "-F",
        "owner={owner}",
        "-F",
        "name={repo}",
        "-f",
        &query,
    ];

    let json = runner.run(dir, "gh", &args)?;

    parse_info(&json)
}

/// The current UTC time as `%Y-%m-%dT%H:%M:%SZ`.
pub fn utc_now() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::path::PathBuf;
    use std::sync::Mutex;

    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    use serde_json::Value;

    use super::*;
    use crate::server::repos::FixedRepos;

    /// The GraphQL reply of the repository `n` with the release `v2` and the newest tag `v3`.
    const RELEASE: &str = r#"{"data":{"repository":{"name":"n","latestRelease":{"tagName":"v2"},"refs":{"nodes":[{"name":"v3"}]}}}}"#;

    /// The GraphQL reply of the repository `n` without a release and with the newest tag `v0.1.5`.
    const TAG: &str = r#"{"data":{"repository":{"name":"n","latestRelease":null,"refs":{"nodes":[{"name":"v0.1.5"}]}}}}"#;

    /// The GraphQL reply of the repository `n` without a release and without tags.
    const NO_VERSION: &str =
        r#"{"data":{"repository":{"name":"n","latestRelease":null,"refs":{"nodes":[]}}}}"#;

    /// The `git remote` output of a checkout with the remote `upstream`.
    const REMOTE: &str = "upstream\n";

    /// The fixed time of a fetch.
    const NOW: &str = "2026-12-05T08:12:00Z";

    /// A runner call: the folder, the program and its arguments.
    type Call = (PathBuf, String, Vec<String>);

    /// A runner that records each call and replies from a queue.
    struct StubRunner {
        calls: Mutex<Vec<Call>>,
        replies: Mutex<VecDeque<Result<String, String>>>,
    }

    impl StubRunner {
        fn new(replies: Vec<Result<String, String>>) -> StubRunner {
            StubRunner {
                calls: Mutex::new(Vec::new()),
                replies: Mutex::new(replies.into()),
            }
        }

        fn calls(&self) -> Vec<Call> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl Runner for StubRunner {
        fn run_with(
            &self,
            dir: &Path,
            program: &str,
            args: &[&str],
            _env: &[(&str, &str)],
        ) -> Result<String, String> {
            let call = (dir.to_path_buf(), program.to_string(), strings(args));
            self.calls.lock().unwrap().push(call);

            let reply = self.replies.lock().unwrap().pop_front();
            reply.unwrap_or_else(|| Err(format!("no reply for {program} {args:?}")))
        }
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    fn now() -> String {
        NOW.to_string()
    }

    /// The `gh pr list` entry of the PR `number` by `author`, updated on day `day` of November 2026.
    fn listed(number: u64, author: Value, day: u32) -> Value {
        json!({
            "number": number,
            "title": format!("PR {number}"),
            "author": author,
            "baseRefName": "main",
            "headRefName": format!("pr-{number}"),
            "isCrossRepository": false,
            "isDraft": false,
            "additions": 1,
            "deletions": 1,
            "url": format!("https://github.com/o/r/pull/{number}"),
            "updatedAt": format!("2026-11-{day:02}T10:00:00Z"),
        })
    }

    /// The `git remote` call in `dir`.
    fn git_remote(dir: &Path) -> Call {
        let args = [GitMode::Safe.options().as_slice(), &["remote"]].concat();

        (dir.to_path_buf(), "git".to_string(), strings(&args))
    }

    /// The `gh api graphql` call in `dir`.
    fn graphql(dir: &Path) -> Call {
        let query = "query=query($owner: String!, $name: String!) { repository(owner: $owner, name: $name) { name latestRelease { tagName } refs(refPrefix: \"refs/tags/\", first: 1, orderBy: {field: TAG_COMMIT_DATE, direction: DESC}) { nodes { name } } } }";
        let args = [
            "api",
            "graphql",
            "-F",
            "owner={owner}",
            "-F",
            "name={repo}",
            "-f",
            query,
        ];

        (dir.to_path_buf(), "gh".to_string(), strings(&args))
    }

    /// The `gh pr list` call in `dir`.
    fn pr_list(dir: &Path) -> Call {
        let args = [
            "pr",
            "list",
            "--state",
            "open",
            "--limit",
            "100",
            "--json",
            prs::LIST_FIELDS,
        ];

        (dir.to_path_buf(), "gh".to_string(), strings(&args))
    }

    /// The percent-encoded `path`.
    fn encoded(path: &Path) -> String {
        utf8_percent_encode(&path.to_string_lossy(), NON_ALPHANUMERIC).to_string()
    }

    /// The `/api/repos/github` target for the main checkout `path`.
    fn github_target(path: &Path) -> String {
        format!("/api/repos/github?path={}", encoded(path))
    }

    /// The `/api/repos/github/cached` target for the main checkout `path`.
    fn cached_target(path: &Path) -> String {
        format!("/api/repos/github/cached?path={}", encoded(path))
    }

    fn body(response: &Response) -> Value {
        serde_json::from_slice(&response.body).unwrap()
    }

    #[test]
    fn parses_the_release_tag() {
        assert_eq!(
            parse_info(RELEASE),
            Ok((Some("n".to_string()), Some("v2".to_string())))
        );
    }

    #[test]
    fn falls_back_to_the_newest_tag() {
        assert_eq!(
            parse_info(TAG),
            Ok((Some("n".to_string()), Some("v0.1.5".to_string())))
        );
    }

    #[test]
    fn no_release_and_no_tag_is_a_null_version() {
        assert_eq!(parse_info(NO_VERSION), Ok((Some("n".to_string()), None)));
    }

    #[test]
    fn wrong_shape_is_an_error() {
        for json in ["{}", r#"{"data":{"repository":null}}"#, "not json"] {
            let error = parse_info(json).unwrap_err();

            assert!(
                error.starts_with("Cannot parse the gh api graphql output"),
                "{json}: {error}"
            );
        }
    }

    #[test]
    fn get_runs_graphql_then_pr_list_in_the_main_checkout() {
        let main = PathBuf::from("/s/o/r/main");
        let repos = FixedRepos(vec![main.clone()]);
        let listing = json!([
            listed(12, json!({ "login": "alice" }), 1),
            listed(13, json!({ "login": "dependabot", "is_bot": true }), 2),
            listed(14, json!({ "login": "bob" }), 3),
        ]);
        let runner = StubRunner::new(vec![
            Ok(REMOTE.to_string()),
            Ok(RELEASE.to_string()),
            Ok(listing.to_string()),
        ]);
        let prs = PrCache::default();
        let cache = GithubCache::default();

        let response = get_with(&repos, &github_target(&main), &runner, &prs, &cache, &now);

        assert_eq!(response.status, 200);
        assert_eq!(
            body(&response),
            json!({ "name": "n", "version": "v2", "prs": 2, "error": null, "fetchedAt": NOW })
        );
        assert_eq!(
            runner.calls(),
            [git_remote(&main), graphql(&main), pr_list(&main)]
        );

        let listed: Vec<u64> = prs
            .list(&main.to_string_lossy())
            .unwrap()
            .iter()
            .map(|pr| pr.number)
            .collect();

        assert_eq!(listed, [14, 12]);
    }

    #[test]
    fn the_cached_route_serves_the_last_reply() {
        let main = PathBuf::from("/s/o/r/main");
        let repos = FixedRepos(vec![main.clone()]);
        let listing = json!([listed(12, json!({ "login": "alice" }), 1)]);
        let runner = StubRunner::new(vec![
            Ok(REMOTE.to_string()),
            Ok(TAG.to_string()),
            Ok(listing.to_string()),
        ]);
        let prs = PrCache::default();
        let cache = GithubCache::default();
        let get = |target: &str| body(&get_with(&repos, target, &runner, &prs, &cache, &now));

        assert_eq!(get(&cached_target(&main)), Value::Null);
        assert!(runner.calls().is_empty());

        let fresh = get(&github_target(&main));

        assert_eq!(get(&cached_target(&main)), fresh);
        assert_eq!(
            fresh,
            json!({ "name": "n", "version": "v0.1.5", "prs": 1, "error": null, "fetchedAt": NOW })
        );
        assert_eq!(runner.calls().len(), 3, "the cached route never runs gh");
    }

    #[test]
    fn a_github_listing_leaves_the_new_prs_unchanged() {
        let main = PathBuf::from("/s/o/r/main");
        let path = main.to_string_lossy().into_owned();
        let repos = FixedRepos(vec![main.clone()]);
        let repo = configured_main(&repos, &github_target(&main)).unwrap();
        let alice = json!({ "login": "alice" });
        let first = json!([listed(1, alice.clone(), 1)]);
        let second = json!([listed(1, alice.clone(), 1), listed(2, alice, 2)]);
        let runner = StubRunner::new(vec![
            Ok(first.to_string()),
            Ok(REMOTE.to_string()),
            Ok(RELEASE.to_string()),
            Ok(second.to_string()),
        ]);
        let prs = PrCache::default();
        let cache = GithubCache::default();

        prs::check_prs(&repo, Some("me"), &runner, &prs).unwrap();
        let checked_at = prs.listed_at(&path);

        let response = get_with(&repos, &github_target(&main), &runner, &prs, &cache, &now);

        assert_eq!(body(&response)["prs"], 2);
        assert_eq!(prs.new_prs(), vec![]);
        assert_eq!(prs.listed_at(&path), checked_at);
    }

    #[test]
    fn a_failed_call_keeps_the_last_values() {
        let main = PathBuf::from("/s/o/r/main");
        let repos = FixedRepos(vec![main.clone()]);
        let alice = json!({ "login": "alice" });
        let two = json!([listed(1, alice.clone(), 1), listed(2, alice.clone(), 2)]);
        let one = json!([listed(1, alice, 1)]);
        let runner = StubRunner::new(vec![
            Ok(REMOTE.to_string()),
            Ok(RELEASE.to_string()),
            Ok(two.to_string()),
            Ok(REMOTE.to_string()),
            Err("graphql down".to_string()),
            Ok(one.to_string()),
            Ok(REMOTE.to_string()),
            Ok(TAG.to_string()),
            Err("pr list down".to_string()),
        ]);
        let prs = PrCache::default();
        let cache = GithubCache::default();
        let fetch = |time: &str| {
            let now = || time.to_string();
            body(&get_with(
                &repos,
                &github_target(&main),
                &runner,
                &prs,
                &cache,
                &now,
            ))
        };

        assert_eq!(
            fetch("2026-12-05T08:00:00Z"),
            json!({ "name": "n", "version": "v2", "prs": 2, "error": null, "fetchedAt": "2026-12-05T08:00:00Z" })
        );
        assert_eq!(
            fetch("2026-12-05T08:05:00Z"),
            json!({ "name": "n", "version": "v2", "prs": 1, "error": "graphql down", "fetchedAt": "2026-12-05T08:05:00Z" })
        );
        assert_eq!(
            fetch("2026-12-05T08:10:00Z"),
            json!({ "name": "n", "version": "v0.1.5", "prs": 1, "error": "pr list down", "fetchedAt": "2026-12-05T08:10:00Z" })
        );
    }

    #[test]
    fn both_failures_join_their_errors() {
        let main = PathBuf::from("/s/o/r/main");
        let repos = FixedRepos(vec![main.clone()]);
        let runner = StubRunner::new(vec![
            Ok(REMOTE.to_string()),
            Err("graphql down".to_string()),
            Err("pr list down".to_string()),
        ]);
        let prs = PrCache::default();
        let cache = GithubCache::default();

        let reply = body(&get_with(
            &repos,
            &github_target(&main),
            &runner,
            &prs,
            &cache,
            &now,
        ));

        assert_eq!(
            reply,
            json!({
                "name": null,
                "version": null,
                "prs": null,
                "error": "graphql down; pr list down",
                "fetchedAt": NOW,
            })
        );
        assert_eq!(prs.list(&main.to_string_lossy()), None);
    }

    #[test]
    fn a_checkout_without_a_remote_gets_null_data_and_no_error() {
        let main = PathBuf::from("/s/o/r/main");
        let repos = FixedRepos(vec![main.clone()]);
        let runner = StubRunner::new(vec![Ok(String::new())]);
        let prs = PrCache::default();
        let cache = GithubCache::default();

        let reply = body(&get_with(
            &repos,
            &github_target(&main),
            &runner,
            &prs,
            &cache,
            &now,
        ));

        assert_eq!(
            reply,
            json!({ "name": null, "version": null, "prs": null, "error": null, "fetchedAt": NOW })
        );
        assert_eq!(runner.calls(), [git_remote(&main)]);
        assert_eq!(
            body(&get_with(
                &repos,
                &cached_target(&main),
                &runner,
                &prs,
                &cache,
                &now
            )),
            reply
        );
    }

    #[test]
    fn a_failed_git_remote_still_runs_gh() {
        let main = PathBuf::from("/s/o/r/main");
        let repos = FixedRepos(vec![main.clone()]);
        let listing = json!([listed(12, json!({ "login": "alice" }), 1)]);
        let runner = StubRunner::new(vec![
            Err("git down".to_string()),
            Ok(RELEASE.to_string()),
            Ok(listing.to_string()),
        ]);

        let reply = body(&get_with(
            &repos,
            &github_target(&main),
            &runner,
            &PrCache::default(),
            &GithubCache::default(),
            &now,
        ));

        assert_eq!(
            reply,
            json!({ "name": "n", "version": "v2", "prs": 1, "error": null, "fetchedAt": NOW })
        );
    }

    #[test]
    fn poll_fills_the_cache_from_one_graphql_query_per_listed_repo() {
        let main = PathBuf::from("/s/o/r/main");
        let unlisted = PathBuf::from("/s/o/u/main");
        let repos = FixedRepos(vec![main.clone(), unlisted.clone()]);
        let alice = json!({ "login": "alice" });
        let listing = json!([listed(1, alice.clone(), 1), listed(2, alice, 2)]);
        let runner = StubRunner::new(vec![Ok(REMOTE.to_string()), Ok(RELEASE.to_string())]);
        let prs = PrCache::default();
        let cache = GithubCache::default();

        prs.store(
            &main.to_string_lossy(),
            &prs::parse_prs(&listing.to_string(), None).unwrap(),
        );

        poll(&repos, &runner, &prs, &cache, &now);

        assert_eq!(
            json!(cache.get(&main.to_string_lossy())),
            json!({ "name": "n", "version": "v2", "prs": 2, "error": null, "fetchedAt": NOW })
        );
        assert_eq!(cache.get(&unlisted.to_string_lossy()), None);
        assert_eq!(runner.calls(), [git_remote(&main), graphql(&main)]);
    }

    #[test]
    fn poll_keeps_the_cached_name_and_version_when_the_query_fails() {
        let main = PathBuf::from("/s/o/r/main");
        let repos = FixedRepos(vec![main.clone()]);
        let listing = json!([listed(1, json!({ "login": "alice" }), 1)]);
        let runner = StubRunner::new(vec![
            Ok(REMOTE.to_string()),
            Err("graphql down".to_string()),
        ]);
        let prs = PrCache::default();
        let cache = GithubCache::default();
        let cached = RepoGithub {
            name: Some("n".to_string()),
            version: Some("v2".to_string()),
            prs: Some(3),
            error: None,
            fetched_at: "2026-12-05T08:00:00Z".to_string(),
        };

        prs.store(
            &main.to_string_lossy(),
            &prs::parse_prs(&listing.to_string(), None).unwrap(),
        );
        cache.store(&main.to_string_lossy(), &cached);

        poll(&repos, &runner, &prs, &cache, &now);

        assert_eq!(
            json!(cache.get(&main.to_string_lossy())),
            json!({ "name": "n", "version": "v2", "prs": 1, "error": "graphql down", "fetchedAt": NOW })
        );
    }

    #[test]
    fn unconfigured_path_is_404() {
        let main = PathBuf::from("/s/o/r/main");
        let other = PathBuf::from("/s/o/r/other");
        let repos = FixedRepos(vec![main.clone()]);
        let runner = StubRunner::new(vec![]);

        for target in [
            "/api/repos/github".to_string(),
            "/api/repos/github?path=".to_string(),
            "/api/repos/github/cached".to_string(),
            github_target(&other),
            cached_target(&other),
            github_target(main.parent().unwrap()),
        ] {
            let response = get_with(
                &repos,
                &target,
                &runner,
                &PrCache::default(),
                &GithubCache::default(),
                &now,
            );

            assert_eq!(response.status, 404, "{target}");
        }

        assert!(runner.calls().is_empty());
    }

    #[test]
    fn an_unknown_route_is_404() {
        let main = PathBuf::from("/s/o/r/main");
        let repos = FixedRepos(vec![main.clone()]);
        let runner = StubRunner::new(vec![]);
        let target = format!("/api/repos/github/other?path={}", encoded(&main));

        let response = get_with(
            &repos,
            &target,
            &runner,
            &PrCache::default(),
            &GithubCache::default(),
            &now,
        );

        assert_eq!(response.status, 404);
        assert!(runner.calls().is_empty());
    }
}
