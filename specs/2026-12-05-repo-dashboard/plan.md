# Repo Dashboard Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the GitHub, Sessions and Terminals pages of Jam Board with a dashboard of repo tiles, fed by a cached GitHub route and refreshed one repo at a time.

**Architecture:** A new server module answers `GET /api/repos/github` and `GET /api/repos/github/cached` with `gh api graphql` plus the existing `gh pr list` code, caching per main checkout. The single-file dashboard (`app/core/dashboard/dashboard.html`) drops the three pages and renders tiles at `#/`. A pure scheduling function, driven by the existing 2-second poll, picks the next due repo.

**Tech Stack:** Rust (core server, Tauri app), plain JS in one HTML file, `node --test` for the dashboard, `cargo test`.

**Spec:** `factory:octonato/jam-factory/repo-dashboard/session-20261205-0812-07f7df6/spec.md`

## Global Constraints

- Name, version and PR count come from `gh` API calls. No page scraping.
- Version: `latestRelease.tagName`, else the newest tag by `TAG_COMMIT_DATE` DESC, else null.
- PR count: the length of the `gh pr list` result through `prs.rs`, bot PRs dropped; the call stores the list in the PR cache.
- Refresh: due when `fetchedAt` is missing or older than 5 minutes; at most one scheduled refresh at a time; at least 3 seconds between the end of one and the start of the next; config order; only while the dashboard route shows and `document.visibilityState === 'visible'`.
- Tiles follow the order of `repos` in the config (the order `api/repos` returns).
- Comments follow `~/.claude/CLAUDE.md`: one sentence stating what the thing is or does.
- `just test` and `just check` in `app/` pass after each task.

## Review Focus

- A repo with no release and no tags: the tile shows no version and no error. (Task 1 test `no_release_and_no_tag_is_a_null_version`; Task 2 test `a tile without a version shows no version`.)
- GraphQL succeeds but `gh pr list` fails (or the reverse): the tile keeps the last good PR count (or name and version) beside the error. (Task 1 test `a_failed_call_keeps_the_last_values`.)
- A repo whose folder is missing (`repo.error`): its tile shows the error, has no buttons, and the scheduler never picks it. (Task 2 test `an error tile has no buttons`; Task 3 test `the scheduler skips repos with an error`.)
- A click on the refresh or `+` button must not open the PRs page. (Task 2 test `tile buttons do not navigate`.)
- Pressing refresh while that repo's scheduled refresh runs starts no second call. (Task 3 test `the refresh button does nothing while its repo refreshes`.)

---

### Task 1: Server route for the GitHub data of a repo

**Files:**
- Create: `app/core/src/server/repo_github.rs`
- Modify: `app/core/src/server/mod.rs` (add `pub mod repo_github;`)
- Modify: `app/core/src/server/api.rs:48-62` (route `["", "api", "repos", "github" | ..]` before `["", "api", "repos"]`)
- Modify: `app/core/src/server/prs.rs:474-500` (extract the list call)

**Interfaces:**
- Produces, in `prs.rs`: `pub fn list_prs(main: &Repo, runner: &dyn Runner, cache: &PrCache) -> Result<Vec<Pr>, String>`, which runs the existing `gh pr list` args, parses, and stores in `cache` on success. The existing private `list` calls it. `pub static CACHE` (or a `pub fn cache() -> &'static PrCache`) so `repo_github` fills the same cache the PRs page reads.
- Produces, in `repo_github.rs`:
  - `pub fn get(repos: &dyn RepoList, target: &str) -> Response`
  - `pub fn get_with(repos: &dyn RepoList, target: &str, runner: &dyn Runner, prs: &PrCache, cache: &GithubCache, now: &dyn Fn() -> String) -> Response`
  - `#[derive(Clone, Serialize)] #[serde(rename_all = "camelCase")] pub struct RepoGithub { pub name: Option<String>, pub version: Option<String>, pub prs: Option<usize>, pub error: Option<String>, pub fetched_at: String }`
  - `#[derive(Default)] pub struct GithubCache` keyed by main checkout path, with `get(&str) -> Option<RepoGithub>` and `store(&str, &RepoGithub)`.
  - `pub fn parse_info(json: &str) -> Result<(Option<String>, Option<String>), String>` giving `(name, version)` from the GraphQL reply.
- Reply JSON: `{"name","version","prs","error","fetchedAt"}`; the cached route replies with that object or `null`.

The GraphQL call runs in the main checkout:
`gh api graphql -F owner={owner} -F name={repo} -f query=<QUERY>` where QUERY is
`query($owner: String!, $name: String!) { repository(owner: $owner, name: $name) { name latestRelease { tagName } refs(refPrefix: "refs/tags/", first: 1, orderBy: {field: TAG_COMMIT_DATE, direction: DESC}) { nodes { name } } } }`.
`{owner}` and `{repo}` are gh placeholders filled from the checkout's repo. Order of calls: GraphQL first, then `list_prs`.

On failure of one call, take that part from the cached reply (or null) and set `error` to the failure; with both failing, join the two messages with `; `. `fetchedAt` is `now()`, a UTC `%Y-%m-%dT%H:%M:%SZ` string (`chrono::Utc`).

- [ ] **Step 1: Write the failing tests** in `repo_github.rs` `mod tests`, with a recording stub `Runner` like `StubRunner` in `prs.rs` tests and a fixed `now`:
  - `parses_the_release_tag`: `{"data":{"repository":{"name":"n","latestRelease":{"tagName":"v2"},"refs":{"nodes":[{"name":"v3"}]}}}}` → `(Some("n"), Some("v2"))`.
  - `falls_back_to_the_newest_tag`: `latestRelease: null`, refs `v0.1.5` → version `Some("v0.1.5")`.
  - `no_release_and_no_tag_is_a_null_version`: `latestRelease: null`, `nodes: []` → `None`.
  - `get_runs_graphql_then_pr_list_in_the_main_checkout`: two stub replies; assert both calls ran in the main path, the first is `gh api graphql …` with the args above, the second the `gh pr list` args; reply `prs` counts only non-bot PRs; `fetchedAt` equals the fixed time; the PR cache now holds the list.
  - `the_cached_route_serves_the_last_reply`: `null` before a fetch; the last reply after; no runner call.
  - `a_failed_call_keeps_the_last_values`: a good fetch, then GraphQL fails and pr list succeeds → name and version kept, `error` holds the GraphQL failure; then pr list fails → `prs` kept, `error` set.
  - `unconfigured_path_is_404`: both routes.
- [ ] **Step 2: Run** `cargo test -p jam-factory-core repo_github` in `app/`. Expected: compile failure or FAIL.
- [ ] **Step 3: Implement** the interfaces above and the route in `api.rs`.
- [ ] **Step 4: Run** `cargo test --locked --all-targets` and `just check` in `app/`. Expected: PASS.
- [ ] **Step 5: Commit.**

### Task 2: Dashboard page of repo tiles

**Files:**
- Modify: `app/core/dashboard/dashboard.html`
- Modify: `app/core/dashboard/dashboard.test.cjs`
- Modify: `app/core/src/server/dashboard.rs` (tests)
- Modify: `GLOSSARY.md`, `README.md`

**Interfaces:**
- Consumes: `GET api/repos/github?path=` and `GET api/repos/github/cached?path=` from Task 1.
- Produces:
  - Route kind `'dashboard'` for `#/` and the empty hash, in the app and in a browser. `parseRoute` loses `'home'`, `'sessions'` and `'terminals'`.
  - `const repoGithub = new Map()`: main path → `{ name, version, prs, error, fetchedAt, refreshing }`.
  - `async function loadCachedGithub(path)`: fills `repoGithub` from the cached route when the map has no entry; renders.
  - `async function refreshRepoGithub(path)`: sets `refreshing`, fetches the fresh route, stores the reply (a failed fetch keeps the values and sets `error`), clears `refreshing`, records `lastRefreshEnded = Date.now()`, renders. Returns at once when the entry is already `refreshing`.
  - `function repoTileHtml(repo)`, `function renderDashboard()`, `function onDashboardClick(event)`.
  - `function repoSessions(repo)`: live sessions of the main checkout and its linked worktrees whose stage is not `done`.
  - `function repoTerminalState(repo)`: `attention`, `busy`, `idle` or null over the tabs of the main checkout and its linked worktrees; `function repoTerminalCount(repo)`.

Remove: the home view (`homePageHtml`, `renderHome`, `homeView`, `homeError`, `HOME_URL`, `HOME_KEY`, `failHomeView`, the `'home'` branch of `githubTarget` and `routeShowsGithub`), the Sessions page (`renderList`, `rowHtml`, org filter and its storage key, `onRowClick`, list keys), the Terminals page (`renderTerminals`, `terminalsHtml`, its selection and keys), `TABS`, `renderTabs`, and their shortcuts-help entries. Keep helpers other pages still use (such as `sessionsOf`, `tint`, `worktreeState`, `terminalsAlertHtml`, `sessionsState`, `markHtml`, `MARK_ICONS`). Anything that sent the user to `#/sessions` or the home page (back targets, `pageOrigin.hash` null case, worktree removal) goes to `#/`.

Header: `<h1><a href="#/">Jam Board</a></h1>` followed by `<span id="alert"></span>` holding `terminalsAlertHtml()`; no `<nav class="tabs">`.

Tile markup: `<div class="repo-tile" data-path="{escaped path}">` holding the title (GitHub name, else `repo.repo`), the `org/repo` key, the version when not null, the four counts (`N PRs`, `N worktrees`, session mark + `N sessions`, terminal mark + `N terminals`), "refreshing…" while refreshing, the GitHub `error` as `config-error`, and buttons `data-action="refresh"` (title `Refresh`) and `data-action="new-worktree"` (title `Create a worktree`). A repo with `repo.error` shows only the title, key and error. The tiles sit in a CSS grid (`grid-template-columns: repeat(auto-fill, minmax(18em, 1fr))`), in `reposState.repos` order.

Clicks: a button click runs its action and stops there (`refresh` → `refreshRepoGithub`, `new-worktree` → `createWorktree`). Any other click on a tile sets `location.hash = prsHash(path)`, or with `event.metaKey` in the app calls `openWindow(prsHash(path))`.

- [ ] **Step 1: Write the failing JS tests** in `dashboard.test.cjs`, using the `dashboard({ fetcher, hash, tauri })` harness:
  - `the root route shows the repo dashboard in the app and in a browser`.
  - `tiles follow the config order and show name, key, version and counts`: two repos with cached replies; first tile title is the GitHub name, key `akka/sdk`, version, `3 PRs`, worktree count, session count excludes a done session, terminal count.
  - `a tile shows the config repo name until the GitHub data loads`.
  - `a tile without a version shows no version`.
  - `the session and terminal marks take the most urgent state`: a blocked session gives `session-blocked`; an attention tab gives `term-attention`.
  - `a tile click opens the PRs page and a command click opens its window`: assert the hash, then the `open_window` invoke with `#/prs/…` in the app.
  - `tile buttons do not navigate`: refresh fetches `api/repos/github?path=…` and the hash stays `#/`; `new-worktree` asks for a name.
  - `an error tile has no buttons`.
  - `the header has no tabs and the title links to the dashboard`.
  - Delete the tests of the removed pages, tabs and org filter.
- [ ] **Step 2: Update the Rust tests** in `dashboard.rs`: replace `dashboard_header_has_sessions_and_terminals_tabs` with `dashboard_header_links_the_title_to_the_dashboard` (no `class="tabs"`, contains `<h1><a href="#/">Jam Board</a></h1>`); drop `dashboard_filters_by_org`; keep `dashboard_shows_the_logo` passing with the new `<h1>`; add `'api/repos/github` to `dashboard_reads_the_api`.
- [ ] **Step 3: Run** `node --test core/dashboard/dashboard.test.cjs` in `app/`. Expected: the new tests FAIL.
- [ ] **Step 4: Implement** the page and the removals in `dashboard.html`. On entering the dashboard, call `loadCachedGithub` for each repo without an entry.
- [ ] **Step 5: Update the docs.** `GLOSSARY.md`: drop **Header tabs**, **Sessions page**, **Terminals page**; set **Home page** (main page) to "The page at the root of Jam Board. It shows one repo tile per main checkout, in config order."; add **Repo tile**: "The card of one main checkout on the home page. It shows the repo's GitHub name, version and counts, and opens its PRs page."; change **GitHub view** to "on a GitHub item or a PR page". `README.md`: replace line 217 with the dashboard description, and "returns to the GitHub tab" (line 255) with "returns to the home page"; fix any other mention of the GitHub tab of the main page.
- [ ] **Step 6: Run** `just test` and `just check` in `app/`. Expected: PASS.
- [ ] **Step 7: Commit.**

### Task 3: Refresh schedule

**Files:**
- Modify: `app/core/dashboard/dashboard.html`
- Modify: `app/core/dashboard/dashboard.test.cjs`

**Interfaces:**
- Consumes: `repoGithub`, `refreshRepoGithub`, `lastRefreshEnded` from Task 2.
- Produces:
  - `const REPO_REFRESH_MS = 5 * 60 * 1000` and `const REPO_REFRESH_GAP_MS = 3000`.
  - `function nextDueRepo(repos, now)`: the path of the first repo in `repos` without `error` whose `repoGithub` entry is missing or has `Date.parse(fetchedAt) <= now - REPO_REFRESH_MS`; null when a refresh runs, when `now - lastRefreshEnded < REPO_REFRESH_GAP_MS`, or when none is due.
  - `function tickRepoRefresh(now = Date.now())`: when the route is `'dashboard'` and `document.visibilityState === 'visible'`, refreshes `nextDueRepo(reposState.repos, now)` if not null. `poll` calls it after `render()`.
  - The refresh button calls `refreshRepoGithub` directly, outside the gap.

- [ ] **Step 1: Write the failing JS tests:**
  - `a repo is due without data or after five minutes`: entries at `now - 299999` and `now - 300000` → only the second is due.
  - `the scheduler picks due repos in config order`.
  - `the scheduler waits three seconds after a refresh ends`: `lastRefreshEnded = now - 2999` → null; `now - 3000` → the repo.
  - `only one scheduled refresh runs at a time`: with one entry `refreshing`, `nextDueRepo` returns null and `tickRepoRefresh` fetches nothing.
  - `the scheduler skips repos with an error`.
  - `the scheduler refreshes only on the visible dashboard`: on `#/prs/…` or with `visibilityState: 'hidden'`, `tickRepoRefresh` fetches nothing. Extend the harness `document` with a settable `visibilityState` (default `'visible'`).
  - `the refresh button does nothing while its repo refreshes`.
- [ ] **Step 2: Run** `node --test core/dashboard/dashboard.test.cjs`. Expected: FAIL.
- [ ] **Step 3: Implement** the constants and functions above.
- [ ] **Step 4: Run** `just test` and `just check` in `app/`. Expected: PASS.
- [ ] **Step 5: Commit.**

### Task 4: Remove the Tauri Home view

**Files:**
- Modify: `app/src-tauri/src/github_view.rs`

**Interfaces:**
- Consumes: Task 2, after which the page never sends `view: 'home'`.
- Produces: `View` with the single variant `Worktree`; `VIEWS` holds one view; `other()` goes, with every call site simplified so showing the worktree view no longer hides another view.

- [ ] **Step 1: Update the tests** in `github_view.rs`: drop the `View::Home` label, `other` and `"home"` deserialization cases; keep `view_label("main", View::Worktree) == "main-github"`; add `home_is_not_a_view` asserting `serde_json::from_str::<View>("\"home\"")` is an error.
- [ ] **Step 2: Run** `cargo test -p jam-board github_view` in `app/` (use the crate name from `app/src-tauri/Cargo.toml`). Expected: FAIL.
- [ ] **Step 3: Remove** `View::Home` and the code that only served it.
- [ ] **Step 4: Run** `just test` and `just check` in `app/`. Expected: PASS.
- [ ] **Step 5: Commit.**
