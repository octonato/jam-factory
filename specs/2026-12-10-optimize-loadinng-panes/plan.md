# Fast TUI load and one Worktrees pane: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `jam-board-tui` shows the worktrees as soon as `GET /api/repos` answers, fills each row as its data arrives, never starts a GitHub call on its own, drops a deleted row at once, and shows one Worktrees pane.

**Architecture:** The server's watch loop also fills the GitHub data cache, and a new route serves the stats of one worktree. The TUI replaces its single poll cycle with three threads: a cache thread that reads only cached or local data every 5 seconds, a stats thread that reads one worktree per call with at most four calls at a time, and a refresh thread that runs the `gh` routes only on `⌘r`. Each thread sends `Update` messages. The UI thread folds them into a `Feed` and rebuilds the board after each one.

**Tech Stack:** Rust 2024, ratatui, crossterm, std threads and `mpsc` channels, serde.

**Spec:** `factory:octonato/jam-factory/optimize-loadinng-panes/session-20261210-1840-646ef77/spec.md`

## Global Constraints

- The TUI never calls `GET /api/prs` or `GET /api/repos/github` except from the refresh thread, which only `⌘r` (`Action::RefreshPrs`) starts.
- The cache cycle runs every 5 seconds (`POLL_EVERY`).
- The stats thread re-reads a worktree 30 seconds after its last read (`STATS_EVERY`), with at most 4 calls in flight (`READERS`).
- Panes: `[1] worktrees` and `[2] repos`. Key `3` does nothing.
- Every gate runs from `app/`: `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked --all-targets`. Unused code fails clippy, so each task wires what it adds or keeps it `pub`.
- Comments follow `~/.claude/CLAUDE.md`: one sentence that says what the thing is or does.
- `GLOSSARY.md` changes in the same task as the pane change.

## Review Focus

1. The server is down when the TUI starts: the panes show `Loading…` and the footer shows the error. The board shows once the server answers. Test in Task 6.
2. A worktree that another tool removes: the stats thread stops reading it once a repos reply no longer lists it. Test in Task 5.
3. A stats reply for a worktree the user just deleted arrives after the delete: the row must not come back. Test in Task 4.
4. `⌘r` pressed again while a refresh runs: no second refresh starts. Test in Task 6.
5. A configured repo whose worktrees cannot be listed: the cycle makes no per-repo call for it and reports its error. Test in Task 6.

---

### Task 1: Server route for the stats of one worktree

**Files:**
- Modify: `app/core/src/server/worktrees.rs` (`stats_reply`, `all_stats`, tests module)

**Interfaces:**
- Produces: `GET /api/worktrees/stats?worktree=<linked worktree path>` answers `200` with one JSON object `{"path","title","additions","deletions","merged"}`, the same shape as one entry of today's `worktrees` list. It answers `404` when the path is not a linked worktree of a configured repo. The main checkout's own path is not a linked worktree. `GET /api/worktrees/stats?path=<main checkout>` is unchanged. When both fields are present, `worktree` wins.

- [ ] **Step 1: Write the failing tests** in the tests module of `worktrees.rs`, using its existing git fixtures:
  - `stats_of_one_worktree_match_its_entry_in_the_repo_stats`: the body of `?worktree=<linked>` equals the entry for that path in the body of `?path=<main>`.
  - `stats_of_an_unknown_worktree_are_not_found`: `?worktree=/nowhere` → status `404`. `?worktree=<main checkout path>` → status `404`.
- [ ] **Step 2: Run** `cargo test -p jam-board-core worktrees` from `app/`. Expected: the new tests fail.
- [ ] **Step 3: Implement.** Move the base-branch lookup out of `all_stats` into `fn base(main: &Repo, runner: &dyn Runner) -> Option<String>`. In `stats_reply`, when `query_field(target, "worktree")` is set, find the configured main whose `worktrees` hold that path (`list(&repos.paths()?)`, skipping the entry equal to `main.path`). Answer `json_response(&json!(stats(&main, worktree, base(&main, runner).as_deref(), runner)))`, else `404`.
- [ ] **Step 4: Run** `cargo test -p jam-board-core`. Expected: PASS.

### Task 2: The watch loop fills the GitHub data cache

**Files:**
- Modify: `app/core/src/server/repo_github.rs`
- Modify: `app/core/src/server/watch.rs` (`run` only)

**Interfaces:**
- Produces in `repo_github.rs`:
  - `pub static CACHE` (today private).
  - `pub fn utc_now() -> String` (today private).
  - `pub fn poll(repos: &dyn RepoList, runner: &dyn Runner, prs: &PrCache, cache: &GithubCache, now: &dyn Fn() -> String)`. For each configured main checkout whose PR cache holds a listing (`prs.list(&main.path).is_some()`), it stores a `RepoGithub` in `cache`: name and version from `repo_info`, `prs` set to the length of the cached listing, `fetched_at: now()`. A failed `repo_info` keeps the cached name and version and sets `error` to its message. A checkout without a git remote gets null data, as `fetch` does. It never runs `gh pr list`.
- The watch loop's `run` calls `repo_github::poll(repos, &runner, &prs::CACHE, &repo_github::CACHE, &repo_github::utc_now)` right after each `poll_github` call. `poll_github` keeps its signature.

Note: the spec says the fetch runs right after each repo's listing. This plan runs it after the listing of every repo, in the same loop pass. It keeps `poll_github` and its 20 test calls unchanged. Only repos that have a cached listing get fetched, which keeps the spec's `githubUser` assumption.

- [ ] **Step 1: Write the failing tests** in the tests module of `repo_github.rs`, with its stub runner and `NOW`:
  - `poll_fills_the_cache_from_one_graphql_query_per_listed_repo`: one main with a cached listing of 2 PRs and one main without a listing. After `poll`, the cache of the first holds `name: "n", version: "v2", prs: 2, error: null, fetchedAt: NOW`. The second has no cache entry. The runner calls are `git remote` and one `gh api graphql` for the first main only, with no `gh pr list`.
  - `poll_keeps_the_cached_name_and_version_when_the_query_fails`: the cache holds `v2`, and the query fails with `graphql down`. The cache then holds `version: "v2"` and `error: "graphql down"`.
- [ ] **Step 2: Run** `cargo test -p jam-board-core repo_github`. Expected: the new tests fail.
- [ ] **Step 3: Implement `poll`.** Have `fetch` reuse the same per-repo storing code, so the two paths keep one way to build the reply. Wire it into `watch.rs` `run`.
- [ ] **Step 4: Run** `cargo test -p jam-board-core`. Expected: PASS.

### Task 3: One Worktrees pane

**Files:**
- Modify: `app/tui/src/board.rs`, `app/tui/src/app.rs`, `app/tui/src/ui.rs`, `app/tui/src/help.rs`, `app/tui/src/poll.rs` (only its uses of `board.mine` and `board.reviews` in tests), `GLOSSARY.md`

**Interfaces:**
- Produces:
  - `pub struct Board { pub worktrees: Vec<Row>, pub repos: Vec<RepoRow> }`. `build` keeps its signature.
  - `pub enum Pane { #[default] Worktrees, Repos }`.
- Behaviour:
  - `build` puts every linked worktree row in `worktrees`, per repo in config order, sorted by branch within a repo.
  - A row is `marked` when `marks.notifications` or `marks.own` holds its worktree and its PR number.
  - `App` keeps one selection per pane. Keys: `1` → `Pane::Worktrees`, `2` → `Pane::Repos`, `3` → nothing.
  - `delete_dialog`: `own = row.author == self.user`. `unmerged = own && !merged` and `force = unmerged || !own`, as today.
  - `ui::draw` lays out the Worktrees pane (`Constraint::Fill(1)`), the Repos pane and the footer. Titles: `[1] worktrees` and `[2] repos`. Empty texts: `No worktrees` and `No repos`.
  - Help `Board` section: `("1 2", "Focus the Worktrees or Repos pane")`. `line_count` stays `24 + 4 + 3`.
  - `GLOSSARY.md`: replace the **Own work pane** and **Reviews pane** entries with `**Worktrees pane**: The top pane of the Jam Board TUI. It lists every linked worktree, mine and the ones that hold other people's PRs, under the main line of its repo.` In **Main line**, write "In the Worktrees pane, it heads the rows of its repo." In **Hidden worktree**, write "the Worktrees pane".

- [ ] **Step 1: Write the failing tests.**
  - `board.rs`: `rows_of_mine_and_others_share_one_list` builds my row `a` without a PR and alice's PR row `f`. It asserts `board.worktrees` paths `["/w/a", "/w/f"]`. `a_row_is_marked_from_either_mark_list` asserts that a mark in `own` and a mark in `notifications` each mark their row.
  - `app.rs`: `focus_follows_1_and_2_and_3_does_nothing`. `delete_warns_only_on_my_unmerged_row` asserts that on my unmerged row the dialog has `unmerged: true, force: true`, and on alice's unmerged row it has `unmerged: false, force: true`.
  - `ui.rs`: `the_two_panes_show_their_titles` finds `[1] worktrees` and `[2] repos`, and no `own work` or `reviews` title.
- [ ] **Step 2: Run** `cargo test -p jam-board-tui`. Expected: compile errors or failures in the new tests.
- [ ] **Step 3: Implement** the pane change in `board.rs`, `app.rs`, `ui.rs` and `help.rs`. Update every existing test fixture that builds `mine` or `reviews` to build `worktrees`. Update the doc comments that name the old panes. Update `GLOSSARY.md`.
- [ ] **Step 4: Run** the three gates from `app/`. Expected: PASS.

### Task 4: Feed state and the deleted outcome

**Files:**
- Create: `app/tui/src/feed.rs` (register `pub mod feed;` in `lib.rs`)
- Modify: `app/tui/src/app.rs` (`Outcome`, `set_outcome`), `app/tui/src/actions.rs` (`Delete` arm and its test), `app/tui/src/client.rs`, `app/tui/src/model.rs` (`WorktreeStats` only if a derive is missing)

**Interfaces:**
- Produces in `feed.rs`:
  ```rust
  pub enum Update {
      Repos(Vec<Repo>),
      Prs { main: String, prs: Vec<Pr> },
      Github { main: String, github: RepoGithub },
      Marks(Marks),
      Rex(HashSet<String>),
      Stats(WorktreeStats),
      /// The first error of a cache cycle, or `None` after a cycle without one.
      Error(Option<String>),
  }

  #[derive(Default)]
  pub struct Feed { /* last value of each piece, and the deleted worktree paths */ }

  impl Feed {
      pub fn apply(&mut self, update: Update);          // ignores Update::Error
      pub fn forget(&mut self, worktree: &str);         // drops its stats, adds it to the deleted set
      pub fn mains(&self) -> Vec<String>;               // paths of the repos without an error, in order
      pub fn board(&self, user: &str) -> Option<Board>; // None before the first Repos
  }
  ```
  `board` calls `board::build` with the repos minus every deleted worktree. `apply(Update::Repos(repos))` drops from the deleted set each path that `repos` no longer lists.
- Produces in `app.rs`: `Outcome::Deleted(String)`, the path of the deleted worktree. `set_outcome` treats it like `Done`.
- Produces in `actions.rs`: `Action::Delete` returns `Ok(Outcome::Deleted(worktree.clone()))` on success.
- Produces in `client.rs`: `Api::worktree_stats(&self, worktree: &str) -> Result<WorktreeStats, String>`, calling `GET /api/worktrees/stats?worktree={encoded}` with `LIST_TIMEOUT`. Add a stub `unreachable!` arm to every test `Api` impl.

- [ ] **Step 1: Write the failing tests** in `feed.rs`:
  - `no_board_before_repos`: after `Marks` and `Rex` only, `board(USER)` is `None`.
  - `the_board_shows_from_repos_alone`: after `Repos` with `/w/a`, the board has one row `/w/a` with no PR and no stats.
  - `updates_in_any_order_build_the_same_board`: apply `Repos, Prs, Stats, Marks` and `Stats, Marks, Repos, Prs` to two feeds. Both boards are equal.
  - `a_forgotten_worktree_stays_hidden_until_repos_drop_it`: after `forget("/w/a")`, the board lacks `/w/a`. A `Repos` that still lists it keeps it hidden. A `Stats` for `/w/a` keeps it hidden. A `Repos` without it, then a `Repos` with it again (a new worktree at the same path), shows it.
  - In `client.rs`: `worktree_stats_parses_one_entry` asserts the request target `/api/worktrees/stats?worktree=%2Fw%2Fa` and the parsed `WorktreeStats`.
  - In `actions.rs`: the delete test expects `Ok(Outcome::Deleted("/w/a".to_string()))`.
- [ ] **Step 2: Run** `cargo test -p jam-board-tui`. Expected: compile errors or failures in the new tests.
- [ ] **Step 3: Implement** `Feed`, `Outcome::Deleted`, the `Delete` arm and `worktree_stats`.
- [ ] **Step 4: Run** the three gates from `app/`. Expected: PASS.

### Task 5: Stats thread

**Files:**
- Create: `app/tui/src/stats.rs` (register `pub mod stats;` in `lib.rs`)

**Interfaces:**
- Consumes: `Api::worktree_stats`, `Update::Stats` (Task 4).
- Produces:
  ```rust
  pub const STATS_EVERY: Duration = Duration::from_secs(30);
  pub const READERS: usize = 4;

  pub enum StatsRequest {
      /// The linked worktrees to read, from the latest repos reply.
      Worktrees(Vec<String>),
      /// Re-read every worktree now.
      ReadAll,
  }

  /// The read schedule of the worktrees.
  pub struct Schedule { /* per worktree: last read and whether a read is in flight */ }

  impl Schedule {
      pub fn set_worktrees(&mut self, worktrees: Vec<String>); // a new worktree is due now; a missing one is dropped
      pub fn read_all(&mut self);                              // every worktree is due now
      pub fn take_due(&mut self, now: Instant, limit: usize) -> Vec<String>; // up to `limit` due worktrees not in flight, marked in flight
      pub fn done(&mut self, worktree: &str, now: Instant);    // records the read, clears in flight
      pub fn wait(&self, now: Instant) -> Option<Duration>;    // time to the next due worktree, None when none is known
  }

  /// Starts the stats thread and gives the sender of its requests.
  pub fn spawn(api: Arc<dyn Api>, updates: Sender<Update>) -> Sender<StatsRequest>;
  ```
- `spawn` runs one dispatcher thread and `READERS` reader threads. The dispatcher waits on requests and read results up to `wait(now)`, hands out `take_due(now, READERS - in_flight)`, sends `Update::Stats` for each good result, and calls `done` for every result, good or failed. A failed read sends nothing. The dispatcher stops when the request sender and the update receiver are gone.

- [ ] **Step 1: Write the failing tests** in `stats.rs`:
  - `new_worktrees_are_due_at_once`: `set_worktrees([a, b])`, then `take_due(t0, 4)` gives `[a, b]`. A second `take_due(t0, 4)` gives `[]`, because both are in flight.
  - `a_read_worktree_is_due_again_after_30_seconds`: after `done(a, t0)`, `take_due` gives nothing at `t0 + STATS_EVERY - 1s` and gives `[a]` at `t0 + STATS_EVERY`.
  - `read_all_makes_every_worktree_due`.
  - `a_dropped_worktree_is_never_read`: `set_worktrees([a])` after `[a, b]`, then `take_due` never gives `b`.
  - `take_due_respects_the_limit`: with 6 due worktrees, `take_due(t0, 4)` gives 4.
  - `the_thread_sends_one_update_per_worktree_and_never_runs_more_than_four_reads`: a stub `Api` whose `worktree_stats` sleeps 50 ms and records the most calls in flight at once. It gets 6 worktrees, then the test receives 6 `Update::Stats` within 5 seconds, and the in-flight maximum is at most 4.
- [ ] **Step 2: Run** `cargo test -p jam-board-tui stats`. Expected: compile errors.
- [ ] **Step 3: Implement** `Schedule` and `spawn`.
- [ ] **Step 4: Run** the three gates from `app/`. Expected: PASS.

### Task 6: Cache thread, refresh thread and the event loop

**Files:**
- Modify: `app/tui/src/poll.rs` (replace `Poller` and `Snapshot`)
- Create: `app/tui/src/refresh.rs` (register `pub mod refresh;` in `lib.rs`)
- Modify: `app/tui/src/run.rs`, `app/tui/src/client.rs` (remove `Api::stats`), `app/tui/src/model.rs` (remove `StatsReply`), and every test `Api` impl

**Interfaces:**
- Consumes: `Feed`, `Update` (Task 4), `stats::spawn` and `StatsRequest` (Task 5), `Outcome::Deleted` (Task 4).
- Produces in `poll.rs`:
  ```rust
  pub const POLL_EVERY: Duration = Duration::from_secs(5);

  /// Runs one cache cycle and sends each reply as an `Update`.
  pub fn cycle(api: &dyn Api, runner: &dyn Runner, updates: &Sender<Update>, stats: &Sender<StatsRequest>);

  /// Runs a cycle at start, every `POLL_EVERY` and on each message of `requests`, until a channel closes.
  pub fn poll(api: &dyn Api, runner: &dyn Runner, requests: &Receiver<()>, updates: &Sender<Update>, stats: &Sender<StatsRequest>);
  ```
  `cycle` order:
  1. `api.repos()`. On success, it sends `Update::Repos` and then `StatsRequest::Worktrees` with the linked worktree paths of the repos without an error (excluding each main path).
  2. For each repo without an error: `api.prs(main, true)` sends `Update::Prs` when the reply has `prs: Some`, and `api.github(main, true)` sends `Update::Github` when it is `Some`.
  3. `api.marks()` sends `Update::Marks`.
  4. `rex::session_labels(runner)` sends `Update::Rex`, or an empty set on failure.
  5. Last, it sends `Update::Error` with the first error of the cycle: the repos call or config error, then each repo error as `{org}/{repo}: {error}`, then each PR reply error, then the marks error.

  When the repos call fails, the cycle skips step 2.
- Produces in `refresh.rs`:
  ```rust
  /// Lists the PRs and fetches the GitHub data of each of `mains` with `gh` through the server, and gives the first error.
  pub fn refresh(api: &dyn Api, mains: &[String]) -> Option<String>;

  /// Runs at most one refresh at a time.
  #[derive(Clone, Default)]
  pub struct Refresher { running: Arc<AtomicBool> }

  impl Refresher {
      /// Starts `job` on its own thread unless a refresh runs, and gives whether it started.
      pub fn start(&self, job: impl FnOnce() + Send + 'static) -> bool;
  }
  ```
  `refresh` calls `api.prs(main, false)` and `api.github(main, false)` for each main in order. A PR reply error counts as `{main}: {error}`.
- `run.rs` event loop:
  - It owns a `Feed` and the `user`, spawns the cache thread (`poll`) and the stats thread (`stats::spawn`), and keeps a `Refresher`.
  - For each `Update`: `Update::Error(error)` → `app.set_poll_error(error)`, else `feed.apply(update)`. After the batch, when any update arrived and `feed.board(&user)` is `Some`, it calls `app.set_board`.
  - `Ok(Outcome::Deleted(worktree))` → `feed.forget(&worktree)`, then it rebuilds the board. Other outcomes go to `app.set_outcome` as today.
  - `Action::RefreshPrs` → `refresher.start(job)`. The job sends `StatsRequest::ReadAll`, runs `refresh(api, &mains)` with `feed.mains()` taken at key time, sends `Err(error)` on the results channel when it returns one, and asks the cache thread for a cycle.
  - Actions that change the board still ask the cache thread for a cycle.

- [ ] **Step 1: Write the failing tests.**
  - `poll.rs`, with a recording stub `Api` and the existing `StubRunner`:
    - `a_cycle_calls_only_cached_and_local_routes`: the calls are `["repos", "cached-prs /m", "cached-github /m", "marks"]`, then one Rex run. No `list` or `fetch` call happens.
    - `the_repos_update_comes_first_and_the_error_last`: the first message is `Update::Repos` and the last is `Update::Error(None)`. The stats channel got `Worktrees(["/w/a", "/w/f"])`.
    - `a_down_server_sends_only_marks_rex_and_the_error`: no `Update::Repos` arrives, and `Update::Error(Some(UNREACHABLE))` is last.
    - `a_repo_that_cannot_list_its_worktrees_gets_no_calls_and_reports_its_error`: no `cached-prs` or `cached-github` call for it, and the error is `o/r: not a git repository`.
    - `an_empty_pr_cache_sends_no_prs_update`.
  - `refresh.rs`:
    - `refresh_lists_and_fetches_each_main_in_order`: the calls are `["list /a", "fetch /a", "list /b", "fetch /b"]`.
    - `refresh_gives_the_first_error`.
    - `a_second_start_while_running_does_not_start`: the first `start` blocks on a channel. A second `start` gives `false`. After the first job ends, `start` gives `true`.
  - `run.rs`: replace the `apply` tests with `an_error_update_sets_the_poll_error_and_other_updates_build_the_board` and `a_deleted_outcome_removes_the_row_at_once`. Factor the batch handling into a function that takes `&mut App`, `&mut Feed` and the received updates and results, so these tests need no terminal.
- [ ] **Step 2: Run** `cargo test -p jam-board-tui`. Expected: compile errors or failures in the new tests.
- [ ] **Step 3: Implement.** Rewrite `poll.rs`, add `refresh.rs` and rewire `run.rs`. Remove `Poller`, `Snapshot`, `PRS_EVERY`, the poll-side `STATS_EVERY`, `Api::stats` and `StatsReply`. Delete the old `Poller` tests.
- [ ] **Step 4: Run** the three gates from `app/`. Expected: PASS.
