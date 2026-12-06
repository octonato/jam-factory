# Tasks: session-20261206-1554-11ac6c4

### T1: The watch store and the notify rule
- source: plan task 1
- status: done
- commit: .@d845b0b

Read `plan.md` first: its **Global Constraints** and **Review Focus** apply to this task.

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
    - `pub(super) fn update(&self, change: impl FnOnce(&mut Vec<Watch>))`. It runs `change` under the lock and saves when the list changed.
  - `RepoList::watches_file(&self) -> Option<PathBuf> { None }`, a default method. `ConfigRepos` returns `self.home.join(CONFIG_DIR).join("watches.json")`, with `CONFIG_DIR` from `jam_factory_store::root`.

A watch notifies when `head` is not null, `head` differs from the worktree's HEAD, and `head` differs from `dismissed`. An unknown worktree HEAD never notifies. The file is `{"watches": [...]}`.

1. Write the failing tests in `watch.rs`'s `mod tests`, with `tempfile::tempdir()`:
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
2. Run `cargo test -p jam-board-core watch` in `app/`. Expect compile errors.
3. Implement `watch.rs`, with the module doc `//! Watches the PRs of live review sessions for new commits.`
   - The file goes through a private `#[derive(Serialize, Deserialize)] struct File { watches: Vec<Watch> }`.
   - Save writes `watches.json.tmp` next to the file, then renames it, after `create_dir_all` of the parent. A failed save logs `jam-board: cannot write {path}: {error}` and keeps the list in memory.
   - `update` compares the list before and after `change`, and saves only on a difference.
4. Run `cargo test -p jam-board-core watch` and `cargo test -p jam-board-core repos` in `app/`. Expect PASS.
5. Run `just test` and `just check` in `app/`. Both pass.

### T2: Registration and the GitHub poll
- source: plan task 2
- status: done
- commit: .@b60338d

Read `plan.md` first: its **Global Constraints** and **Review Focus** apply to this task.

**Files:**
- Modify: `app/core/src/server/watch.rs`
- Modify: `app/core/src/server/prs.rs`: `LIST_FIELDS` gains `headRefOid`. `Pr` gains `pub head: String`, filled from `headRefOid`, empty when missing.
- Modify: `app/core/src/server/mod.rs`: `Server::start` starts the thread.

**Interfaces:**
- Consumes: T1's `Watches::update`, `Watches::list` and `Watches::set_local_head`. Also `prs::{Runner, SystemRunner, PrCache, CACHE, list_prs}`, `worktrees::linked_worktree`, `repos::list` and `Store::list_sessions`.
- Produces:
  - `pub const SCAN_EVERY: Duration = Duration::from_secs(5);`
  - `pub const POLL_EVERY: Duration = Duration::from_secs(5 * 60);`
  - `impl Watches { pub fn scan(&self, store: &dyn Store, repos: &dyn RepoList, runner: &dyn Runner) -> bool }`. It returns true when it added a watch. It runs three steps:
    1. Each live session with `flow: review`, a `pr` and a `worktree` that is a linked worktree of a configured main checkout (`linked_worktree`) gets a watch when it has none. The new watch is `{ repo: <main checkout path>, number: pr, worktree, head: None, dismissed: None }`. Archived sessions and build or vibe sessions register nothing.
    2. It drops each watch whose worktree folder no longer exists.
    3. It reads `git rev-parse HEAD` (`GitMode::Safe`, trimmed) in each watched worktree and calls `set_local_head`. A failed call keeps the last value.
  - `impl Watches { pub fn poll_github(&self, repos: &dyn RepoList, runner: &dyn Runner, cache: &PrCache) }`. For each distinct `repo` among the watches, it finds the main checkout with `repos::list(&repos.paths()?)` by `path` and runs `list_prs`.
    - For each watched PR in the list, it stores `headRefOid` as `head`.
    - For each watched PR missing from a successful list, it runs `gh pr view {number} --json state` in the main checkout. When `state` is `MERGED` or `CLOSED`, the watch ends.
    - A failed `gh` call changes no watch.
  - `pub fn start(watches: Arc<Watches>, store: Arc<dyn Store>, repos: Arc<dyn RepoList>, stop: Arc<AtomicBool>) -> io::Result<JoinHandle<()>>`. The thread is named `jam-board-watch`. It polls GitHub first, then loops: it scans, polls GitHub when the scan added a watch or `POLL_EVERY` has passed, and sleeps `SCAN_EVERY`. It exits when `stop` is set. It uses `SystemRunner { bin: None }` and `&prs::CACHE`.
  - `Server` gains a `watches: Arc<Watches>` field. `Server::start` builds it with `Watches::load(repos.watches_file())`. It calls `watch::start` only when `repos.watches_file()` is `Some`. `Drop` does not join the watch thread.

1. Write the failing tests in `watch.rs`. Use a local `SessionsStore` that implements `Store`: `list_sessions` returns its `Vec<SessionEntry>`, and every other method is `unreachable!()`. Use a stub `Runner` that records `(dir, program, args)` and replies from a queue, as `refresh.rs` tests do. Use a real git main checkout with one linked worktree, as `refresh.rs::checkouts` builds it, so `linked_worktree` finds it.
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
2. Run `cargo test -p jam-board-core watch` in `app/`. Expect FAIL.
3. Implement `scan`, `poll_github` and `start`, and wire `Server::start`. `scan` reads `data["flow"]`, `data["pr"]` (a `u64`), `data["worktree"]` and `data["archived"]` from each `SessionEntry`. The `gh pr view` call is `["pr", "view", "{number}", "--json", "state"]`.
4. Run `cargo test -p jam-board-core` in `app/`. Expect PASS. Existing `tests/server.rs` tests use `FixedRepos`, so they start no thread.
5. Run `just test` and `just check` in `app/`. Both pass. Existing dashboard tests that compare PR JSON must accept the new `head` field. Update their fixtures if they fail.

### T3: The notification routes and the refresh hook
- source: plan task 3
- status: done
- commit: .@da3ceac

Read `plan.md` first: its **Global Constraints** and **Review Focus** apply to this task.

**Files:**
- Modify: `app/core/src/server/watch.rs` (routes)
- Modify: `app/core/src/server/api.rs` (route arms, and a `watches: &Watches` parameter on `get` and `post`)
- Modify: `app/core/src/server/mod.rs` (`Shared` and `handle` carry `watches`)
- Modify: `app/core/src/server/refresh.rs` (`post` and `post_with` take `watches: &Watches`)
- Test: `app/core/tests/server.rs` (one end-to-end case)

**Interfaces:**
- Consumes: T1's `Watches::notifications`, `Watches::dismiss` and `Watches::set_local_head`.
- Produces:
  - `pub fn get(watches: &Watches) -> Response` answers `GET /api/notifications` with `json_response(&json!({ "notifications": watches.notifications() }))`.
  - `pub fn post(watches: &Watches, request: &Request) -> Response` answers `POST /api/notifications/dismiss?path={worktree}`. It replies 403 when `!same_origin(request)`, 404 for a missing `path` or when `dismiss` returns false, and otherwise 204 (`Response::new(204, TEXT, Vec::new())`).
  - `api::get` routes `["", "api", "notifications"]` to `watch::get`. `api::post` routes `["", "api", "notifications", "dismiss"]` to `watch::post`.
  - `handle(store, repos, terminals, watches, port, request)` gains `watches: &Watches` after `terminals`.
  - `refresh::post(repos, watches, request)` and `refresh::post_with(repos, watches, request, runner)`: on `Ok(Refreshed { head, .. })`, they call `watches.set_local_head(&worktree.path, &head)` before replying.

1. Write the failing tests:
   - In `watch.rs`:
     - `get_lists_only_notifying_watches`: one notifying watch and one with `head == local HEAD` give a body with exactly the notifying one.
     - `dismiss_checks_the_origin_and_the_path`: a request with `Origin: http://evil` is 403. No `path` is 404. An unknown `path` is 404. A known path is 204, after which `notifications()` is empty.
     - `a_dismiss_survives_a_scan`: after a dismiss, a `scan` with the same sessions keeps `dismissed`.
   - In `refresh.rs`: `a_refresh_clears_the_worktree_notification`. Use the existing stub-runner fast-forward test setup with a watch on the worktree, `head: Some(P)` and local HEAD `L`. After a 200, `watches.notifications()` is empty.
   - In `tests/server.rs`: `the_notifications_route_answers`. Start a server with `FixedRepos(vec![])`. `GET /api/notifications` replies 200 with `{"notifications":[]}`.
2. Run `cargo test -p jam-board-core` in `app/`. Expect FAIL.
3. Implement the routes and the plumbing, following `refresh::post_with` for `same_origin`, `segments` and `query_field`.
4. Run `cargo test -p jam-board-core` in `app/`. Expect PASS.
5. Run `just test` and `just check` in `app/`. Both pass.

### T4: The red dot on the board, and the docs
- source: plan task 4
- status: done
- commit: .@5359cec

Read `plan.md` first: its **Global Constraints** and **Review Focus** apply to this task.

**Files:**
- Modify: `app/core/dashboard/dashboard.html`
- Modify: `app/core/dashboard/dashboard.test.cjs`
- Modify: `README.md`, `GLOSSARY.md`

**Interfaces:**
- Consumes: `GET api/notifications` and `POST api/notifications/dismiss?path=…` from T3. A notification is `{ repo, number, worktree, head }`, where `repo` is the main checkout path and `worktree` the linked worktree path.
- Produces, in `dashboard.html`:
  - `let notifications = []`, the last list loaded.
  - `async function loadNotifications()`. `poll` runs it in its `Promise.all`. A failed or invalid reply keeps `notifications`.
  - `function worktreeNotification(path)`: the notification whose `worktree` is `path`, or undefined.
  - `function repoNotificationCount(path)`: the count of notifications whose `repo` is `path`.
  - `const NOTIFY_DOT`: the red-dot markup, a `<span class="notify-dot" title="…">`, with CSS for a small red circle that uses the board's danger color variable.
  - `function dismissAction(pr)`: `{ action: 'dismiss', title: \`New commits on PR #${pr.number}. Dismiss (x)\`, icon: … }`. The icon is a filled red dot in the 16×16 action style.
  - `async function dismissNotification(path)`. It posts `api/notifications/dismiss?path=${encodeURIComponent(path)}`. On 2xx it removes the entry from `notifications` and renders. Otherwise it calls `tell(\`Could not dismiss: ${text}\`)`.

Copy, verbatim:
- tile title: `New commits on 1 PR you review` / `New commits on {n} PRs you review`
- PR row title: `New commits since your review`
- card button title: `New commits on PR #{n}. Dismiss (x)`
- error: `Could not dismiss: {reply text}`
- help row: `x`, `Dismiss the new-commits notification`, in **Worktree page** and **Session item**

1. Write the failing tests in `dashboard.test.cjs`. `reviewApp` gains a `notifications = []` parameter, and its fetcher answers `api/notifications` with `JSON.stringify({ notifications })`. The repo tile tests use the home-page setup that the existing `repo-tile` tests use.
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
2. Run `node --test app/core/dashboard/dashboard.test.cjs`. Expect the new tests to FAIL.
3. Implement the board:
   - `repoTileHtml`: put the dot inside `.title`, after the name, when `repoNotificationCount(repo.path) > 0`.
   - `prRowHtml`: put the dot after `worktreeMarksHtml(worktree)` when `worktree` has a notification.
   - `worktreePrHtml`: put `actionButtons([dismissAction(pr)])` first when `worktreeNotification(worktree.path)` exists.
   - The card's click handler for `dismiss` calls `dismissNotification(worktree.path)`.
   - `x` in the worktree page and session item key handlers, next to `u`. It returns false when the shown worktree has no notification.
   - Add the help rows to `SHORTCUTS` after the `u` rows.
4. Run `node --test app/core/dashboard/dashboard.test.cjs`. Expect PASS.
5. Write the docs:
   - `README.md`: after the branch refresh paragraph, add a paragraph on watches. It says:
     - Any live review session watches its PR.
     - The server checks the PR's head every 5 minutes.
     - A red dot shows on the repo tile, the PR row and the worktree card when the head moves past the worktree's HEAD.
     - `u` clears the dot by refreshing the branch. The dot button or `x` dismisses it.
     - The watch ends when the PR is merged or closed, or the worktree is removed.
     - The server keeps the watches in `~/.jam-factory/watches.json`.
   - `GLOSSARY.md`, **Jam Board** section, after **Branch refresh**:
     - `**Watch**: The server's record of a PR with a live review session. It ends when the PR is merged or closed, or its worktree is removed.`
     - `**Notification dot** (red dot): The mark on a repo tile, a PR row and a worktree card. It shows that a watched PR's head moved past its worktree's HEAD.`
6. Run `just test` and `just check` in `app/`. Both pass.

### T5: A refresh can show the dot it should clear
- source: round 1 F1
- status: done
- commit: .@70ecbae

**Problem:** After a refresh, `refresh::post_with` stores the new local HEAD but keeps the PR head from the last poll. When the author pushed after that poll, the worktree holds the newest head, yet the dot shows for up to 5 minutes. A refresh is meant to clear the dot.

**Location:** `app/core/src/server/refresh.rs:113`, with `app/core/src/server/watch.rs:115`.

**Evidence:** a watch holds head `bbb` and the local HEAD is `bbb`, so no dot shows. `post_with` then fast-forwards to the PR head `aaa` and returns 200. `notifications()` now returns one entry with `head: "bbb"`. The test `a_refresh_clears_the_worktree_notification` covers only a refresh to the head the watch already holds.

**Fix:**
- `refresh_branch` returns the fresh PR head P in `Refreshed::head` on every success path.
- Add `pub fn refreshed(&self, worktree: &str, number: u64, head: &str)` to `Watches`. It sets the worktree's local HEAD to `head`, and sets `head` of the watch with that worktree and PR number to `head`, under the lock, and saves.
- `refresh::post_with` calls `watches.refreshed(&worktree.path, pr, &head)` on success, in place of `set_local_head`.

**Test:** in `refresh.rs`, `a_refresh_past_the_last_poll_shows_no_dot`. Use the fast-forward stub. The watch on the worktree for PR 12 has `head: Some("bbb")`, and the local HEAD is `bbb`. The refresh fast-forwards to `aaa` and replies 200. Afterwards `notifications()` is empty, and the watch's `head` is `Some("aaa")`.

Run `just test` and `just check` in `app/`. Both pass.

### T6: The dot shows when the worktree is ahead of the PR head
- source: round 1 F2
- status: done
- commit: .@0638120

**Problem:** The notify rule in `Watches::notifications` is `head != local`, so any difference shows the dot. The README and the glossary say the dot shows when the PR head moves past the worktree's HEAD. A worktree that already holds the PR head, or is ahead of it, shows "New commits" although nobody pushed.

**Location:** `app/core/src/server/watch.rs:115`.

**Scenarios:**
- `/jam:review --fix` on a review session commits fixes in the worktree and does not push. Within 5 s, `scan` reads the new HEAD. It differs from the GitHub head, so a dot shows.
- The author pushes C after the poll recorded B. The review skill's verify step runs `git pull --ff-only`, or the user pulls in a terminal. The local HEAD is C and the watch holds B, so the dot shows for up to 5 minutes.

**Fix:**
- In `scan`, for each watch with a `head` that differs from the worktree's HEAD, run `git merge-base --is-ancestor <head> HEAD` (`GitMode::Safe`) in the worktree.
- Keep in memory, next to the local HEADs, the pairs (worktree, head) for which the command succeeded: the worktree already holds that head.
- `notifications` skips a watch whose (worktree, head) pair is in that set.
- A failed command means not held. This covers a pushed head that is not fetched yet, which git does not know, so a real push still shows the dot.
- A head that changed since the last scan has no pair, so it notifies until the next scan checks it.

**Tests:** in `watch.rs`, with the stub runner:
- `a_worktree_ahead_of_the_head_does_not_notify`: local HEAD `ccc`, watch head `bbb`, and `merge-base --is-ancestor bbb HEAD` succeeds. After `scan`, `notifications()` is empty.
- `an_unknown_head_still_notifies`: the same with `merge-base` failing. After `scan`, there is one notification.
- `the_notify_rule` keeps passing.

Run `just test` and `just check` in `app/`. Both pass.

### T7: One worktree with two watched PRs shows a false dot that x cannot clear
- source: round 1 F3
- status: done
- commit: .@383c711

**Problem:** The review skill tells the user to run `gh pr checkout {pr}` in the current worktree. Reviewing PR 12 and then PR 13 in worktree W leaves two live review sessions on W. `register` dedups by repo and number only, so W gets a watch for each PR. The notify rule, the card and `dismiss` all assume one watch per worktree.
- Watch 12 compares PR 12's head with W's HEAD, which now holds PR 13. A dot shows although nobody pushed to PR 12.
- The card button reads "New commits on PR #13": `dismissAction` takes the number from the worktree's PR, not from the notification (`app/core/dashboard/dashboard.html:2379`).
- `dismiss` always picks the first watch on W (`watch.rs:132`). After watch 12 is dismissed, a push to PR 13 shows a dot that `x` cannot clear. The server dismisses watch 12 again and returns 204. The client hides the dot, and the next 2 s poll brings it back.

**Location:** `app/core/src/server/watch.rs:132`, `watch.rs:115`, `app/core/dashboard/dashboard.html:2379`.

**Fix:**
- `Watch` gains `branch: Option<String>`, with `#[serde(default)]`. `register` sets it to the linked worktree's branch.
- `scan` also reads the worktree's branch with `git symbolic-ref --short -q HEAD` (`GitMode::Safe`), and keeps it in memory next to the local HEAD.
- A watch with a `branch` notifies only while the worktree's branch equals it. A watch with no `branch` skips this check.
- `dismiss` takes the PR number: `pub fn dismiss(&self, worktree: &str, number: u64) -> bool`. The route becomes `POST /api/notifications/dismiss?path={worktree}&number={n}`, and replies 404 when `number` is missing or not a positive integer (use `prs::pr_number`).
- The board sends the notification's `number` in the dismiss POST. The card button's title uses the notification's `number`, not the worktree PR's.

**Tests:**
- `watch.rs`:
  - `a_watch_on_another_branch_does_not_notify`: watch 12 with `branch: Some("pr-12")`, while the worktree's branch is `pr-13`, gives no notification. With the branch `pr-12` it does.
  - `dismiss_targets_the_pr`: watches 42 and 43 on `/m-fix`, both notifying. `dismiss("/m-fix", 43)` leaves watch 42's notification and removes 43's.
  - The route test checks that a missing or bad `number` is 404.
- `dashboard.test.cjs`: the dismiss POST URL is `api/notifications/dismiss?path=${encodedFixLogin}&number=12`. A notification for PR 13 on the worktree of PR 12 gives the card title `New commits on PR #13. Dismiss (x)`.

Update `README.md` if it names the route. Run `just test` and `just check` in `app/`. Both pass.

### T8: An ended watch comes back and polls GitHub every 5 s
- source: round 1 F4
- status: done
- commit: .@b29b501

**Problem:** `poll_main` ends the watch of a merged or closed PR (`watch.rs:247`). `register` skips only archived sessions and missing worktrees, so the next `scan` adds the watch again and returns `added = true`. `run` then polls GitHub at once (`watch.rs:341`), the poll ends the watch again, and the cycle repeats every 5 s. It stops only when the user archives the session or removes the worktree. Each cycle runs `gh pr list` and `gh pr view`, and rewrites `~/.jam-factory/watches.json` twice. That is about 1,440 `gh pr list` calls per hour for each merged PR.

**Location:** `app/core/src/server/watch.rs:185`.

**Evidence:** scan a live review session of PR 12, then poll with `gh pr list` replying `[]` and `gh pr view` replying `MERGED`. The watch list is empty. A second `scan` returns `true` and lists `Watch { number: 12, head: None, .. }` again.

**Fix:**
- `Watch` gains `ended: bool`, with `#[serde(default)]`.
- `poll_main` sets `ended = true` on a merged or closed PR, instead of removing the watch.
- `register` keeps skipping a PR that already has a watch, ended or not, so it never re-adds an ended watch.
- `poll_github` skips ended watches. They never notify, and `dismiss` ignores them.
- `scan` still drops a watch whose worktree folder is gone, ended or not.

**Tests:** in `watch.rs`:
- `an_ended_watch_stays_ended`: the evidence scenario. After the poll, the watch has `ended: true`. A second `scan` returns `false`, and the list still holds the one ended watch. A second `poll_github` runs no `gh` call for it.
- `an_ended_watch_goes_with_its_worktree`: removing the worktree folder drops the ended watch on the next `scan`.
- Update `a_merged_or_closed_pr_ends_its_watch` to check `ended: true`.

Run `just test` and `just check` in `app/`. Both pass.
