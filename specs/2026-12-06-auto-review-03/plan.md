# Notify new commits on a reviewed PR: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The server watches each PR that has a live review session, and Jam Board shows a red dot when the PR's head moves past the worktree's HEAD.

**Architecture:** A new module, `app/core/src/server/watch.rs`, holds a `Watches` value: the watches stored in `~/.jam-factory/watches.json`, plus each worktree's HEAD in memory. A background thread started by `Server::start` registers watches from the store every 5 s and polls GitHub every 5 min. Two routes serve and dismiss notifications. The board polls them every 2 s and draws the dot on the repo tile, the PR row and the worktree card.

**Tech Stack:** Rust (std threads, serde, serde_json), `gh` and `git` through `prs::Runner`, the single-file board `app/core/dashboard/dashboard.html` with its node tests.

**Spec:** `factory:octonato/jam-factory/auto-review/session-20261206-1554-11ac6c4/spec.md`

## Global Constraints

- Store file: `~/.jam-factory/watches.json`, shaped `{ "watches": [{ "repo", "number", "worktree", "head", "dismissed" }] }`. A missing file means no watches. Each write replaces the whole file.
- Session scan every 5 seconds. GitHub poll at start, every 5 minutes, and right after a scan adds a watch.
- Only live sessions with `flow: review`, a `pr` and a `worktree` that is a linked worktree of a configured main checkout register a watch.
- A watch notifies when `head` is not null, `head` differs from the worktree's HEAD, and `head` differs from `dismissed`.
- Routes: `GET /api/notifications` replies `{ "notifications": [{ "repo", "number", "worktree", "head" }] }`. `POST /api/notifications/dismiss?path={worktree}` replies 204, 403 for another origin (`same_origin`), 404 for a missing path or a path with no watch.
- Board copy, verbatim:
  - tile title: `New commits on 1 PR you review` / `New commits on {n} PRs you review`
  - PR row title: `New commits since your review`
  - card button title: `New commits on PR #{n}. Dismiss (x)`
  - error: `Could not dismiss: {reply text}`
  - help row: `x`, `Dismiss the new-commits notification`, in **Worktree page** and **Session item**
- Glossary entries, verbatim, in the **Jam Board** section after **Branch refresh**:
  - `**Watch**: The server's record of a PR with a live review session. It ends when the PR is merged or closed, or its worktree is removed.`
  - `**Notification dot** (red dot): The mark on a repo tile, a PR row and a worktree card. It shows that a watched PR's head moved past its worktree's HEAD.`
- Comments follow `~/.claude/CLAUDE.md`: one sentence stating what the item is or does.
- `just test` and `just check` in `app/` pass after every task.

## Review Focus

1. A corrupt `watches.json` must not stop the server. Expected: the server logs the error to stderr, starts with no watches, and the next write replaces the file. Test in Task 1.
2. When GitHub is offline, `gh pr list` fails on every poll. Expected: no watch ends and `head` keeps its last value, so a shown dot stays. Test in Task 2.
3. When `git rev-parse HEAD` fails or has not run yet, the worktree's HEAD is unknown. Expected: no dot until a HEAD is known. Test in Task 1.
4. A review session may run in the main checkout or in a folder no config lists. Expected: no watch. Test in Task 2.
5. The thread and the routes write the same file at the same time. Expected: one lock covers each read-modify-write, and no update is lost. Covered by the `Mutex` design in Task 1. Task 3 tests a dismiss followed by a scan.

---

### Task 1: The watch store and the notify rule

**Files:**
- Create: `app/core/src/server/watch.rs`
- Modify: `app/core/src/server/mod.rs` (add `pub mod watch;`)
- Modify: `app/core/src/server/repos.rs` (`RepoList` gains `watches_file`, `ConfigRepos` implements it)

**Interfaces:**
- Produces:
  - `pub struct Watch { pub repo: String, pub number: u64, pub worktree: String, pub head: Option<String>, pub dismissed: Option<String> }`, with serde `Serialize`, `Deserialize`, `Clone`, `Debug` and `PartialEq`.
  - `pub struct Notification { pub repo: String, pub number: u64, pub worktree: String, pub head: String }`, with `Serialize`.
  - `pub struct Watches`, which holds `file: Option<PathBuf>` and one `Mutex` over the watch list plus a `HashMap<String, String>` from worktree path to its HEAD.
  - `impl Watches`:
    - `pub fn load(file: Option<PathBuf>) -> Watches`. With `None`, it starts empty and never writes. A missing file starts empty. An unreadable or invalid file logs `jam-board: cannot read {path}: {error}` to stderr and starts empty.
    - `pub fn list(&self) -> Vec<Watch>`
    - `pub fn notifications(&self) -> Vec<Notification>`
    - `pub fn dismiss(&self, worktree: &str) -> bool`. It sets `dismissed = head` and saves. It returns false when no watch has that worktree.
    - `pub fn set_local_head(&self, worktree: &str, head: &str)`
    - `pub(super) fn update(&self, change: impl FnOnce(&mut Vec<Watch>))`. It runs `change` under the lock and saves when the list changed. Task 2 uses it.
  - `RepoList::watches_file(&self) -> Option<PathBuf> { None }`, a default method. `ConfigRepos` returns `self.home.join(CONFIG_DIR).join("watches.json")`, with `CONFIG_DIR` from `jam_factory_store::root`.

- [ ] **Step 1: Write the failing tests** in `watch.rs`'s `mod tests`, with `tempfile::tempdir()`:
  - `a_missing_file_has_no_watches`: `Watches::load(Some(dir/"watches.json")).list()` is empty.
  - `a_corrupt_file_starts_empty`: write `"{"` to the file. `load` gives an empty list. After `update` adds a watch, the file parses again.
  - `watches_survive_a_reload`: `update` pushes `Watch { repo: "/m", number: 42, worktree: "/m-fix", head: Some("bbb"), dismissed: None }`. A second `load` of the same file lists that watch. The file parses as `{"watches":[{"repo":"/m","number":42,"worktree":"/m-fix","head":"bbb","dismissed":null}]}`.
  - `the_notify_rule`: one watch on `/m-fix` with local HEAD `aaa` from `set_local_head`:
    - `head: None` gives no notification.
    - `head: Some("aaa")` gives none.
    - `head: Some("bbb")` gives `[Notification { repo: "/m", number: 42, worktree: "/m-fix", head: "bbb" }]`.
    - `head: Some("bbb")` with `dismissed: Some("bbb")` gives none.
    - `head: Some("ccc")` with `dismissed: Some("bbb")` gives one.
  - `an_unknown_local_head_does_not_notify`: `head: Some("bbb")` and no `set_local_head` call give no notification.
  - `dismiss_sets_the_dismissed_head`: `dismiss("/m-fix")` returns true. The watch's `dismissed` becomes `Some("bbb")`, and a reload sees it. `dismiss("/other")` returns false.
  - `no_file_never_writes`: `Watches::load(None)` accepts `update` and `dismiss` and creates no file.
  - In `repos.rs` tests: `ConfigRepos { home }.watches_file()` is `Some(home/".jam-factory"/"watches.json")`, and `FixedRepos(vec![]).watches_file()` is `None`.

- [ ] **Step 2: Run the tests and watch them fail**

Run: `cargo test -p jam-board-core watch` in `app/`.
Expected: compile errors, because `watch` does not exist.

- [ ] **Step 3: Implement `watch.rs`**, with the module doc `//! Watches the PRs of live review sessions for new commits.`
  - The file is `{"watches": [...]}`, through a private `#[derive(Serialize, Deserialize)] struct File { watches: Vec<Watch> }`.
  - Save writes `watches.json.tmp` next to the file, then renames it, after `create_dir_all` of the parent. A failed save logs `jam-board: cannot write {path}: {error}` and keeps the list in memory.
  - `update` compares the list before and after `change`, and saves only on a difference.

- [ ] **Step 4: Run the tests and watch them pass**

Run: `cargo test -p jam-board-core watch` and `cargo test -p jam-board-core repos` in `app/`.
Expected: PASS.

- [ ] **Step 5: Run `just test` and `just check` in `app/`**

Expected: both pass.

### Task 2: Registration and the GitHub poll

**Files:**
- Modify: `app/core/src/server/watch.rs`
- Modify: `app/core/src/server/prs.rs`: `LIST_FIELDS` gains `headRefOid`. `Pr` gains `pub head: String`, filled from `headRefOid`, empty when missing.
- Modify: `app/core/src/server/worktrees.rs`: `linked_worktree` stays `pub(super)`. No change is needed when `watch.rs` sits in the same parent module.
- Modify: `app/core/src/server/mod.rs`: `Server::start` starts the thread.

**Interfaces:**
- Consumes: Task 1's `Watches::update`, `Watches::list` and `Watches::set_local_head`. Also `prs::{Runner, SystemRunner, PrCache, CACHE, list_prs}`, `worktrees::linked_worktree`, `repos::list` and `Store::list_sessions`.
- Produces:
  - `pub const SCAN_EVERY: Duration = Duration::from_secs(5);`
  - `pub const POLL_EVERY: Duration = Duration::from_secs(5 * 60);`
  - `impl Watches { pub fn scan(&self, store: &dyn Store, repos: &dyn RepoList, runner: &dyn Runner) -> bool }`. It runs the three steps of "Every 5 seconds" in the spec and returns true when it added a watch.
  - `impl Watches { pub fn poll_github(&self, repos: &dyn RepoList, runner: &dyn Runner, cache: &PrCache) }`. It runs "Every 5 minutes" in the spec for each distinct `repo` among the watches. It finds each main checkout with `repos::list(&repos.paths()?)` by `path`.
  - `pub fn start(watches: Arc<Watches>, store: Arc<dyn Store>, repos: Arc<dyn RepoList>, stop: Arc<AtomicBool>) -> io::Result<JoinHandle<()>>`. The thread is named `jam-board-watch`. It polls GitHub first, then loops: it scans, polls GitHub when the scan added a watch or `POLL_EVERY` has passed, and sleeps `SCAN_EVERY`. It exits when `stop` is set. It uses `SystemRunner { bin: None }` and `&prs::CACHE`.
  - `Server` gains a `watches: Arc<Watches>` field. `Server::start` builds it with `Watches::load(repos.watches_file())`. It calls `watch::start` only when `repos.watches_file()` is `Some`. `Drop` does not join the watch thread.

- [ ] **Step 1: Write the failing tests** in `watch.rs`. Use a local `SessionsStore` that implements `Store`: `list_sessions` returns its `Vec<SessionEntry>`, and every other method is `unreachable!()`. Use a stub `Runner` that records `(dir, program, args)` and replies from a queue, as `refresh.rs` tests do. Use a real git main checkout with one linked worktree, as `refresh.rs::checkouts` builds it, so `linked_worktree` finds it.
  - `a_live_review_session_registers_a_watch`: a session with `data = {"flow":"review","pr":12,"worktree":<linked>}` gives one watch `{ repo: <main>, number: 12, worktree: <linked>, head: None, dismissed: None }`, and `scan` returns true. A second `scan` returns false and keeps one watch.
  - `other_sessions_register_nothing`: no watch comes from any of these:
    - `flow: build` with a `pr`
    - `flow: vibe`
    - `flow: review` with no `pr`
    - `flow: review` with `archived: true`
    - `flow: review` whose `worktree` is the main checkout
    - `flow: review` whose `worktree` is a folder no config lists
  - `a_removed_worktree_drops_its_watch`: a watch whose worktree folder does not exist is gone after `scan`.
  - `scan_reads_each_worktree_head`: after `scan`, with the stub answering `rev-parse HEAD` with `aaa\n`, a watch with `head: Some("bbb")` notifies. With `head: Some("aaa")` it does not. A failed `rev-parse` keeps the last HEAD.
  - `poll_stores_the_pr_head`: the stub answers `gh pr list` with one PR, number 12 and `headRefOid` `bbb`. After `poll_github`, the watch's `head` is `Some("bbb")`, and `cache.list(<main>)` holds PR 12 with `head == "bbb"`.
  - `a_merged_or_closed_pr_ends_its_watch`: `gh pr list` answers `[]`, and `gh pr view 12 --json state` answers `{"state":"MERGED"}`. The watch is gone. The same holds for `CLOSED`. With `{"state":"OPEN"}` the watch stays.
  - `a_failed_gh_call_changes_nothing`: a failed `gh pr list` keeps the watch and its `head`. A list without PR 12 followed by a failed `gh pr view` keeps the watch.
  - In `prs.rs` tests: `parse_prs` of a PR with `"headRefOid":"bbb"` gives `head == "bbb"`. `LIST_FIELDS` ends with `,headRefOid`.

- [ ] **Step 2: Run the tests and watch them fail**

Run: `cargo test -p jam-board-core watch` in `app/`.
Expected: FAIL, because `scan` and `poll_github` do not exist.

- [ ] **Step 3: Implement `scan`, `poll_github` and `start`**, and wire `Server::start`.
  - `scan` reads `data["flow"]`, `data["pr"]` (a `u64`), `data["worktree"]` and `data["archived"]` from each `SessionEntry`.
  - The HEAD read uses `runner.git(worktree, GitMode::Safe, &["rev-parse", "HEAD"])`, trimmed.
  - The `gh pr view` call is `["pr", "view", "{number}", "--json", "state"]`, run in the main checkout.

- [ ] **Step 4: Run the tests and watch them pass**

Run: `cargo test -p jam-board-core` in `app/`.
Expected: PASS. Existing `tests/server.rs` tests use `FixedRepos`, so they start no thread.

- [ ] **Step 5: Run `just test` and `just check` in `app/`**

Expected: both pass. Existing dashboard tests that compare PR JSON must accept the new `head` field. Update their fixtures if they fail.

### Task 3: The notification routes and the refresh hook

**Files:**
- Modify: `app/core/src/server/watch.rs` (routes)
- Modify: `app/core/src/server/api.rs` (route arms, and a `watches: &Watches` parameter on `get` and `post`)
- Modify: `app/core/src/server/mod.rs` (`Shared` and `handle` carry `watches`)
- Modify: `app/core/src/server/refresh.rs` (`post` and `post_with` take `watches: &Watches`)
- Test: `app/core/tests/server.rs` (one end-to-end case)

**Interfaces:**
- Consumes: Task 1's `Watches::notifications`, `Watches::dismiss` and `Watches::set_local_head`.
- Produces:
  - `pub fn get(watches: &Watches) -> Response` answers `GET /api/notifications` with `json_response(&json!({ "notifications": watches.notifications() }))`.
  - `pub fn post(watches: &Watches, request: &Request) -> Response` answers `POST /api/notifications/dismiss`.
  - `api::get` routes `["", "api", "notifications"]` to `watch::get`. `api::post` routes `["", "api", "notifications", "dismiss"]` to `watch::post`.
  - `handle(store, repos, terminals, watches, port, request)` gains `watches: &Watches` after `terminals`.
  - `refresh::post(repos, watches, request)` and `refresh::post_with(repos, watches, request, runner)`: on `Ok(Refreshed { head, .. })`, they call `watches.set_local_head(&worktree.path, &head)` before replying.

- [ ] **Step 1: Write the failing tests**
  - In `watch.rs`:
    - `get_lists_only_notifying_watches`: one notifying watch and one with `head == local HEAD` give a body with exactly the notifying one.
    - `dismiss_checks_the_origin_and_the_path`: a request with `Origin: http://evil` is 403. No `path` is 404. An unknown `path` is 404. A known path is 204, after which `notifications()` is empty.
    - `a_dismiss_survives_a_scan`: after a dismiss, a `scan` with the same sessions keeps `dismissed`.
  - In `refresh.rs`: `a_refresh_clears_the_worktree_notification`. Use the existing stub-runner fast-forward test setup with a watch on the worktree, `head: Some(P)` and local HEAD `L`. After a 200, `watches.notifications()` is empty.
  - In `tests/server.rs`: `the_notifications_route_answers`. Start a server with `FixedRepos(vec![])`. `GET /api/notifications` replies 200 with `{"notifications":[]}`.

- [ ] **Step 2: Run the tests and watch them fail**

Run: `cargo test -p jam-board-core` in `app/`.
Expected: FAIL, because the routes do not exist.

- [ ] **Step 3: Implement the routes and the plumbing**, following `refresh::post_with` for `same_origin`, `segments` and `query_field`. The 204 reply is `Response::new(204, TEXT, Vec::new())`.

- [ ] **Step 4: Run the tests and watch them pass**

Run: `cargo test -p jam-board-core` in `app/`.
Expected: PASS.

- [ ] **Step 5: Run `just test` and `just check` in `app/`**

Expected: both pass.

### Task 4: The red dot on the board, and the docs

**Files:**
- Modify: `app/core/dashboard/dashboard.html`
- Modify: `app/core/dashboard/dashboard.test.cjs`
- Modify: `README.md`, `GLOSSARY.md`

**Interfaces:**
- Consumes: `GET api/notifications` and `POST api/notifications/dismiss?path=…` from Task 3.
- Produces, in `dashboard.html`:
  - `let notifications = []`, the last list loaded.
  - `async function loadNotifications()`. `poll` runs it in its `Promise.all`. A failed or invalid reply keeps `notifications`.
  - `function worktreeNotification(path)`: the notification whose `worktree` is `path`, or undefined.
  - `function repoNotificationCount(path)`: the count of notifications whose `repo` is `path`.
  - `const NOTIFY_DOT`: the red-dot markup, a `<span class="notify-dot" title="…">`, with CSS for a small red circle that uses the board's danger color variable.
  - `function dismissAction(pr)`: `{ action: 'dismiss', title: \`New commits on PR #${pr.number}. Dismiss (x)\`, icon: … }`. The icon is a filled red dot in the 16×16 action style.
  - `async function dismissNotification(path)`. It posts `api/notifications/dismiss?path=${encodeURIComponent(path)}`. On 2xx it removes the entry from `notifications` and renders. Otherwise it calls `tell(\`Could not dismiss: ${text}\`)`.

- [ ] **Step 1: Write the failing tests** in `dashboard.test.cjs`. `reviewApp` gains a `notifications = []` parameter, and its fetcher answers `api/notifications` with `JSON.stringify({ notifications })`. The repo tile tests use the home-page setup that the existing `repo-tile` tests use.
  - `a notification shows the dot on the worktree card`: `reviewApp` with `[{ repo: <fixLogin's main>, number: 12, worktree: fixLogin.path, head: 'bbb' }]`. The card's HTML matches `/data-action="dismiss" title="New commits on PR #12\. Dismiss \(x\)"[^]*data-action="review"/`. Without a notification, the card has no `data-action="dismiss"`.
  - `the dismiss button and x post the dismiss`:
    - `clickCard(app, 'dismiss')` posts `api/notifications/dismiss?path=${encodedFixLogin}`, and the button is gone after `settle()`.
    - `press(app, 'x')` on the worktree page posts the same URL.
    - `x` on the GitHub item posts it too.
    - `x` on a session item (`#/o/r/main/s1`) posts it too, and the hash stays.
  - `x does nothing without a notification`: `press(app, 'x')` returns false, and `posts` is empty.
  - `a failed dismiss tells why`: `postReply` gives status 404 with text `gone`. `messages` is `['Could not dismiss: gone']`.
  - `the PR row shows the dot`: on the PRs page, the row of PR 12 holds `class="notify-dot" title="New commits since your review"`. The other rows have none.
  - `the repo tile counts the notifying PRs`: one notification gives `title="New commits on 1 PR you review"`. Two give `title="New commits on 2 PRs you review"`. None gives no `notify-dot` on the tile.
  - `a failed notifications load keeps the last list`: the first poll loads one notification. A later reply of status 500 leaves the dot on the card.
  - `the shortcuts list x`: the shortcuts dialog holds `Dismiss the new-commits notification` in **Worktree page** and **Session item**.

- [ ] **Step 2: Run the tests and watch them fail**

Run: `node --test app/core/dashboard/dashboard.test.cjs`
Expected: the new tests FAIL.

- [ ] **Step 3: Implement the board**
  - `repoTileHtml`: put the dot inside `.title`, after the name, when `repoNotificationCount(repo.path) > 0`.
  - `prRowHtml`: put the dot after `worktreeMarksHtml(worktree)` when `worktree` has a notification.
  - `worktreePrHtml`: put `actionButtons([dismissAction(pr)])` first when `worktreeNotification(worktree.path)` exists.
  - The card's click handler for `dismiss` calls `dismissNotification(worktree.path)`.
  - `x` in the worktree page and session item key handlers, next to `u`. It returns false when the shown worktree has no notification.
  - Add the help rows to `SHORTCUTS` after the `u` rows.

- [ ] **Step 4: Run the tests and watch them pass**

Run: `node --test app/core/dashboard/dashboard.test.cjs`
Expected: PASS.

- [ ] **Step 5: Write the docs**
  - `README.md`: after the branch refresh paragraph, add a paragraph on watches. It says:
    - Any live review session watches its PR.
    - The server checks the PR's head every 5 minutes.
    - A red dot shows on the repo tile, the PR row and the worktree card when the head moves past the worktree's HEAD.
    - `u` clears the dot by refreshing the branch. The dot button or `x` dismisses it.
    - The watch ends when the PR is merged or closed, or the worktree is removed.
    - The server keeps the watches in `~/.jam-factory/watches.json`.
  - `GLOSSARY.md`: the two entries from **Global Constraints**, after **Branch refresh**.

- [ ] **Step 6: Run `just test` and `just check` in `app/`**

Expected: both pass.
