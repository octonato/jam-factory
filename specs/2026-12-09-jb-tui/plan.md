# Jam Board TUI Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add `jam-board-tui`, a lazygit-style terminal client of `jam-factory-server` that lists my worktrees and the PRs I review, marks the rows that need action, and opens a row in Zed, IntelliJ, lazygit, Rex or Jam Board Desktop.

**Architecture:** A new workspace crate `app/tui` (lib + bin) polls the server's HTTP API on a background thread and renders two panes with ratatui. The server's watch thread in `app/core/src/server/watch.rs` gains own-PR watches, exposed as `own` in `GET /api/notifications`. `jb`'s `jam-board://open` link code moves into `jam-board-core` so both binaries share it.

**Tech Stack:** Rust 1.95 (edition 2024), ratatui 0.29, crossterm 0.28, serde, serde_json, httparse 1, percent-encoding 2, url 2.

**Spec:** `spec.md` in this session (`factory:octonato/jam-factory/jb-tui/session-20261209-1809-c083cf1/spec.md`). Read it before each task.

## Global Constraints

- All Rust code lives under `app/`. Run every cargo and just command from `app/`.
- Every new `.rs` file starts with the Apache header in `app/header.txt`, as a `//` comment block, like the existing files.
- Package and binary name: `jam-board-tui`. Library name: `jam_board_tui`. `jb` keeps its name and behavior.
- Server port and GitHub user come from `jam_factory_store::root::resolve_port` and `resolve_github_user`.
- The TUI calls only the server, on `127.0.0.1:{port}`, with `Host: 127.0.0.1:{port}` and no `Origin` header.
- Polls: `/api/repos`, `/api/notifications` and `/api/prs/cached?path=…` every 5 seconds; `/api/prs?path=…` at start, when a repo's cached `prs` is `null`, every 5 minutes, and on `r`.
- Version shown in the footer: `jam_board_core::version::BUILD_VERSION`, as `v{BUILD_VERSION}`.
- Footer key list, verbatim: `z zed  i intellij  g lazygit  t rex  j board  esc dismiss  r refresh  q quit`.
- Quit dialog text, verbatim: ` Quit jam-board-tui?  Confirm (q), Cancel (n/Esc) `.
- Pane titles, verbatim: `1 My work` and `2 Reviews`. Empty texts: `No worktrees`, `No PRs under review`, `Loading…`.
- Unreachable server text: `jam-factory-server not reachable on port {port}`.
- Rex session label: `{author}@{org}/{repo}/{branch}`, `branch` being the last `/` segment of the worktree's branch, or the short sha when HEAD is detached.
- Comments follow `~/.claude/CLAUDE.md`: one sentence stating what the thing is or does.
- Gates: `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked --all-targets`. When a task adds a dependency, run `cargo build` once without `--locked` to update `Cargo.lock`, then run the gates.

## Review Focus

1. A worktree whose branch matches PRs in two repos with the same branch name: matching must stay within the worktree's own main checkout. Test in Task 3.
2. The selected worktree disappears on refresh while it is the last row: the selection moves to the new last row, and an empty pane has no selection. Test in Task 4.
3. The server goes down mid-session: the panes keep their last rows and the footer shows the unreachable text; a later successful cycle clears it. Test in Task 6.
4. A review or comment by the GitHub user on their own PR, including one posted before the watch existed: it never sets the own mark. Test in Task 1.
5. A branch or path with spaces, `+` or `&` in the dismiss and open queries: the server receives the exact path. Test in Task 2.

---

### Task 1: Own-PR watches in the server

**Files:**
- Modify: `app/core/src/server/watch.rs`

**Interfaces:**
- Consumes: `RepoList::github_user()`, `repos::list`, `prs::list_prs`, `prs::Pr { number, author, branch, .. }`, `PrCache`.
- Produces:
  - `Watch` gains `#[serde(default, skip_serializing_if = "std::ops::Not::not")] pub own: bool`.
  - `pub struct OwnNotification { pub repo: String, pub number: u64, pub worktree: String }` (Serialize, Debug, PartialEq).
  - `impl Watches { pub fn own_notifications(&self) -> Vec<OwnNotification> }`.
  - `GET /api/notifications` returns `{"notifications": [...], "reviewed": [...], "own": [...]}`; `own` items have `repo` (main checkout path), `number` and `worktree`.

Behavior, from the spec's **Server change: own-PR watches**:

- `poll_github` polls every configured main checkout when `repos.github_user()` gives `Some(user)`, else only the watched ones as today.
- `poll_main`, after `list_prs`, registers an own watch for each linked worktree of `main` whose `branch` equals a listed PR's `branch` and whose PR `author` equals the user. It skips a PR that already has a watch with the same `repo` and `number`. The new watch has `own: true`, `branch` set to the worktree's branch, and the other fields as `register` sets them.
- For an own watch, `poll_main` always fetches the activity, with comments and reviews by the user left out. Add a parameter `exclude: Option<&str>` to `comments()`. It skips any record whose `user.login` equals it. Existing callers pass `None`.
- A new own watch's first activity sets `acknowledged_comments` to `activity.latest()`, or to a `Comments` at the current time with `ids: Some(vec![])` when there is none. Earlier activity then never marks it.
- `notifications()` and `reviewed()` skip own watches. `own_notifications()` lists the live own watches on their branch (`on_branch`) whose `comments` are after `acknowledged_comments` (`comments_after`).
- `dismiss` works for both kinds unchanged. Removed worktrees and merged or closed PRs end own watches through the existing code.

- [ ] **Step 1: Write the failing tests** in the `tests` module of `watch.rs`, using the existing `StubRunner`, `checkouts`, `listed` and `activity_replies` helpers (extend `listed` with an author when needed):

```rust
#[test]
fn an_own_pr_registers_an_own_watch_without_a_mark() // own watch exists, own_notifications() is empty
#[test]
fn a_comment_by_someone_else_marks_an_own_watch() // second poll with a later comment by "alice": own_notifications() == [OwnNotification { repo, number, worktree }]
#[test]
fn the_users_own_comments_and_reviews_never_mark_an_own_watch() // later comment and review by the config user: own_notifications() is empty
#[test]
fn own_watches_ignore_commits_and_stay_out_of_review_lists() // PR head moves: notifications(), reviewed() and own_notifications() are empty
#[test]
fn dismiss_clears_an_own_mark() // dismiss(worktree, number) == true, then own_notifications() is empty
#[test]
fn a_merged_own_pr_ends_its_watch() // PR missing from the list and `gh pr view` says MERGED: watch.ended
#[test]
fn a_watches_file_without_own_loads_as_review_watches() // JSON without "own" parses with own == false
#[test]
fn get_lists_own_marks() // get(&watches) body has "own": [{"repo", "number", "worktree"}]
```

The tests need a `RepoList` whose `github_user()` returns `Some("me")`. Add a small test repo list for it next to the existing helpers.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p jam-board-core watch::`
Expected: the new tests fail to compile or fail.

- [ ] **Step 3: Implement the behavior above in `watch.rs`**

- [ ] **Step 4: Run the gates**

Run: `cargo fmt --all -- --check && cargo clippy --all-targets --locked -- -D warnings && cargo test --locked --all-targets`
Expected: all pass, including every existing `watch.rs` test.

---

### Task 2: TUI crate, API types and HTTP client

**Files:**
- Modify: `app/Cargo.toml` (add `"tui"` to `members`)
- Create: `app/tui/Cargo.toml`
- Create: `app/tui/src/lib.rs`, `app/tui/src/main.rs`
- Create: `app/tui/src/model.rs`, `app/tui/src/client.rs`

**Interfaces:**
- Produces, in `model.rs` (all `Deserialize, Debug, Clone, PartialEq`):

```rust
pub struct ReposReply { pub error: Option<String>, pub repos: Vec<Repo> }
pub struct Repo { pub org: String, pub repo: String, pub path: String, pub error: Option<String>, pub worktrees: Vec<Worktree> }
pub struct Worktree { pub path: String, pub branch: Option<String>, pub head: Option<String> }
pub struct PrsReply { pub error: Option<String>, pub prs: Option<Vec<Pr>> }
#[serde(rename_all = "camelCase")]
pub struct Pr { pub number: u64, pub title: String, pub author: String, pub branch: String, pub draft: bool, pub ci: Ci, pub review: Review }
#[serde(rename_all = "kebab-case")] pub enum Ci { None, Passing, Pending, Failing }
#[serde(rename_all = "kebab-case")] pub enum Review { None, Commented, ReviewRequired, Approved, ChangesRequested }
pub struct Marks { #[serde(default)] pub notifications: Vec<Mark>, #[serde(default)] pub own: Vec<Mark> }
pub struct Mark { pub repo: String, pub number: u64, pub worktree: String }
```

Unknown JSON fields are ignored. `Marks` also derives `Default`.

- Produces, in `client.rs`:

```rust
pub trait Api: Send + Sync {
    fn repos(&self) -> Result<ReposReply, String>;
    fn prs(&self, main: &str, cached: bool) -> Result<PrsReply, String>; // /api/prs/cached or /api/prs
    fn marks(&self) -> Result<Marks, String>;                             // /api/notifications
    fn open(&self, tool: &str, worktree: &str) -> Result<(), String>;      // POST /api/open/{tool}?path=
    fn dismiss(&self, worktree: &str, number: u64) -> Result<(), String>; // POST /api/notifications/dismiss?path=&number=
}
pub struct Client { port: u16 }
impl Client { pub fn new(port: u16) -> Client }
impl Api for Client
```

`Client` opens a `TcpStream` to `127.0.0.1:{port}` per request and sends `Host: 127.0.0.1:{port}`, `Connection: close` and, on POST, `Content-Length: 0`. It reads to EOF and parses the head with `httparse::Response`. Query values are percent-encoded with `percent_encoding::utf8_percent_encode` and `NON_ALPHANUMERIC`. Read timeout: 5 s, and 120 s for `prs(_, false)`. A connect failure gives `jam-factory-server not reachable on port {port}`. A non-2xx status gives the body text, or `HTTP {status}` when the body is empty.

`app/tui/Cargo.toml`: package `jam-board-tui`, workspace version, edition and license, `[lib] name = "jam_board_tui"`, `[[bin]] name = "jam-board-tui" path = "src/main.rs"`. Dependencies: `jam-board-core` and `jam-factory-store` by path, `ratatui = "0.29"`, `crossterm = "0.28"`, `serde` with `derive`, `serde_json = "1"`, `httparse = "1"`, `percent-encoding = "2"`. Dev: `tempfile = "3"` if needed.

`main.rs` in this task only prints `jam-board-tui {BUILD_VERSION}` and exits. A `// FIXME` comment marks it as temporary. Task 7 replaces it.

- [ ] **Step 1: Write the failing tests** in `client.rs`, against a stub server: a `TcpListener` on `127.0.0.1:0` that serves one canned reply per connection and records the request bytes.

```rust
#[test]
fn repos_parses_the_reply() // body {"error":null,"repos":[{"org":"o","repo":"r","path":"/m","github":"o/r","name":null,"branch":"main","error":null,"worktrees":[{"path":"/w","branch":"o/f","head":null}]}]} → repos[0].worktrees[0].branch == Some("o/f")
#[test]
fn cached_prs_before_the_first_listing_are_none() // {"error":null,"prs":null} → prs == None; request line "GET /api/prs/cached?path=%2Fm HTTP/1.1"
#[test]
fn prs_parse_ci_and_review() // a PR with "ci":"failing","review":"changes-requested" and extra fields
#[test]
fn marks_default_missing_lists() // {"notifications":[],"reviewed":[]} → own is empty
#[test]
fn open_and_dismiss_encode_the_path() // path "/a/b c+d&e": request target "/api/notifications/dismiss?path=%2Fa%2Fb%20c%2Bd%26e&number=7"; Host header "127.0.0.1:{port}"; no Origin header
#[test]
fn an_error_status_gives_the_body() // 500 "boom" → Err("boom")
#[test]
fn a_closed_port_is_unreachable() // port with no listener → Err("jam-factory-server not reachable on port {port}")
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p jam-board-tui`
Expected: compile errors or failures.

- [ ] **Step 3: Implement `model.rs`, `client.rs`, `lib.rs` (declares the modules) and the temporary `main.rs`**

- [ ] **Step 4: Update `Cargo.lock` and run the gates**

Run: `cargo build -p jam-board-tui`, then the gates.
Expected: all pass.

---

### Task 3: Board building

**Files:**
- Create: `app/tui/src/board.rs`

**Interfaces:**
- Consumes: `model::{Repo, Pr, Marks}`.
- Produces:

```rust
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub worktree: String,      // worktree path
    pub org: String,
    pub repo: String,
    pub branch: String,        // the worktree's branch, or its short sha when HEAD is detached
    pub pr: Option<Pr>,
    pub marked: bool,
}
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Board { pub mine: Vec<Row>, pub reviews: Vec<Row> }
pub fn build(repos: &[Repo], prs: &HashMap<String, Vec<Pr>>, marks: &Marks, user: &str) -> Board
```

`prs` is keyed by the main checkout `path`. A worktree matches the first PR of its own main checkout whose `branch` equals the worktree's branch. A detached worktree matches no PR. Rows with no PR or with `pr.author == user` go to `mine`. The others go to `reviews`. Within each pane, rows follow `repos` order, then `branch` ascending. A `mine` row is marked when `marks.own` holds its `worktree` and PR `number`. A `reviews` row is marked when `marks.notifications` holds them. A repo with `error` set contributes no rows.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn worktrees_without_a_pr_or_with_my_pr_are_mine()
#[test]
fn worktrees_with_someone_elses_pr_are_reviews()
#[test]
fn a_detached_worktree_is_mine_with_its_short_sha() // branch == head, pr == None
#[test]
fn matching_stays_within_the_main_checkout() // two repos each with a PR on branch "f"; each worktree gets its own repo's PR
#[test]
fn rows_follow_repo_order_then_branch()
#[test]
fn marks_come_from_own_for_mine_and_notifications_for_reviews() // a mark in the wrong list does not mark the row
#[test]
fn a_repo_with_an_error_has_no_rows()
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p jam-board-tui board::`
Expected: fail.

- [ ] **Step 3: Implement `build`**

- [ ] **Step 4: Run the gates**

Expected: all pass.

---

### Task 4: App state, keys and selection

**Files:**
- Create: `app/tui/src/app.rs`

**Interfaces:**
- Consumes: `board::{Board, Row}`.
- Produces:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane { Mine, Reviews }
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Open { tool: &'static str, worktree: String },         // "zed" or "intellij"
    Lazygit { worktree: String },
    Rex { author: String, row: Row },
    Board { worktree: String },
    Dismiss { worktree: String, number: u64 },
    RefreshPrs,
    Quit,
}
pub struct App { /* private fields */ }
impl App {
    pub fn new(user: String) -> App;
    pub fn set_board(&mut self, board: Board);
    pub fn board(&self) -> Option<&Board>;          // None until the first set_board
    pub fn focus(&self) -> Pane;
    pub fn selected(&self, pane: Pane) -> Option<usize>;
    pub fn confirming_quit(&self) -> bool;
    pub fn error(&self) -> Option<&str>;
    pub fn set_error(&mut self, error: Option<String>);
    pub fn key(&mut self, key: crossterm::event::KeyEvent) -> Option<Action>;
}
```

Rules, from the spec's **Keys**, **Quit dialog** and **Selection**:

- Focus starts on `Pane::Mine`. `1` and `2` set it. `↑` and `↓` move within the focused pane and stop at the ends.
- Each pane remembers its selected worktree path. `set_board` keeps the selection on that path. When the path is gone, it keeps the old index, clamped to the last row. An empty pane has no selection. A non-empty pane with no selection selects row 0.
- `z` gives `Open { tool: "zed", .. }`, `i` gives `"intellij"`, `g` gives `Lazygit`, `j` gives `Board`, and `t` gives `Rex`. The `author` is the user in `Mine`, and the PR author in `Reviews`. These keys give `None` when the focused pane has no row.
- `Esc` gives `Dismiss` only when the selected row is `marked` and has a PR.
- `r` gives `RefreshPrs`.
- `q` opens the quit dialog. In the dialog, `q` gives `Quit`, and `n` or `Esc` closes it. Every other key gives `None` and leaves it open.
- `Ctrl+C` gives `Quit` in every state.
- Any key press clears the error.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn focus_starts_on_mine_and_follows_1_and_2()
#[test]
fn arrows_move_and_stop_at_the_ends()
#[test]
fn the_selection_follows_its_worktree_across_boards()
#[test]
fn a_vanished_last_row_moves_the_selection_to_the_new_last_row()
#[test]
fn an_empty_pane_has_no_selection_and_row_keys_do_nothing()
#[test]
fn row_keys_give_their_actions() // z, i, g, j, t on Mine (author == user) and on Reviews (author == PR author)
#[test]
fn esc_dismisses_only_a_marked_row()
#[test]
fn q_asks_and_q_again_quits()
#[test]
fn n_or_esc_cancels_and_other_keys_are_ignored_in_the_dialog()
#[test]
fn ctrl_c_quits_from_the_dialog_and_the_board()
#[test]
fn a_key_clears_the_error()
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p jam-board-tui app::`

- [ ] **Step 3: Implement `App`**

- [ ] **Step 4: Run the gates**

---

### Task 5: Rendering

**Files:**
- Create: `app/tui/src/ui.rs`

**Interfaces:**
- Consumes: `App` getters from Task 4, `board::Row`, `model::{Ci, Review}`, `jam_board_core::version::BUILD_VERSION`.
- Produces: `pub fn draw(frame: &mut ratatui::Frame, app: &App)`.

Layout, from the spec's **Screen**: pane 1 on top and pane 2 below, splitting the height above a one-line footer. Each pane is a bordered block titled `1 My work` or `2 Reviews`. The focused pane's border is highlighted, and only it shows its selected row highlighted. Rows hold the columns in the spec's **Rows**. The mark is an orange `●` (`Color::Rgb(255, 165, 0)`) or a blank. CI glyphs: `✓` passing, `✗` failing, `…` pending, blank for none. Review text: `commented`, `review required`, `approved` and `changes`, blank for none. The draft tag is `draft`. Before the first board, both panes show `Loading…`. Empty panes show `No worktrees` and `No PRs under review`. The footer shows the key list from Global Constraints, or the error when there is one, with `v{BUILD_VERSION}` right-aligned. While confirming quit, a centered bordered dialog with the verbatim text is drawn over the panes, after `ratatui::widgets::Clear`.

- [ ] **Step 1: Write the failing tests** with `ratatui::backend::TestBackend` (100×20), asserting on the buffer's text:

```rust
#[test]
fn loading_shows_in_both_panes()
#[test]
fn rows_show_mark_repo_branch_and_pr() // "●", "octonato/jam-factory", "jb-tui", "#212", "changes"
#[test]
fn empty_panes_show_their_texts()
#[test]
fn the_footer_shows_the_keys_and_the_version() // contains "esc dismiss" and format!("v{BUILD_VERSION}")
#[test]
fn an_error_replaces_the_keys()
#[test]
fn the_quit_dialog_shows_its_text()
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p jam-board-tui ui::`

- [ ] **Step 3: Implement `draw`**

- [ ] **Step 4: Run the gates**

---

### Task 6: Poller and key actions

**Files:**
- Create: `app/tui/src/poll.rs`, `app/tui/src/runner.rs`, `app/tui/src/rex.rs`, `app/tui/src/actions.rs`
- Create: `app/core/src/link.rs`; modify `app/core/src/lib.rs`, `app/core/Cargo.toml` (add `url = "2"`)
- Modify: `app/jb/src/main.rs` (use the moved link code), `app/jb/Cargo.toml` (keep `url` only if still used)

**Interfaces:**
- Consumes: `client::Api`, `model::*`, `board::{build, Board, Row}`, `app::Action`.
- Produces:

```rust
// core/src/link.rs
pub fn open_link(path: &Path) -> Result<url::Url, String>   // jam-board://open?path=…, moved from jb's `link`

// runner.rs
pub trait Runner: Send + Sync { fn run(&self, program: &str, args: &[String]) -> Result<String, String>; } // stdout, or stderr / status on failure
pub struct SystemRunner;

// rex.rs
pub fn label(author: &str, org: &str, repo: &str, branch: &str) -> String  // last `/` segment of branch
pub fn open_session(runner: &dyn Runner, label: &str, window: &str, worktree: &str) -> Result<(), String>

// poll.rs
pub struct Snapshot { pub board: Board, pub error: Option<String> }
pub struct Poller { /* last good repos, prs by main path, marks, last full PR refresh */ }
impl Poller {
    pub fn new(user: String) -> Poller;
    pub fn cycle(&mut self, api: &dyn Api, now: Instant, force_prs: bool) -> Snapshot;
}
pub const POLL_EVERY: Duration = Duration::from_secs(5);
pub const PRS_EVERY: Duration = Duration::from_secs(5 * 60);

// actions.rs
pub fn run(action: &Action, api: &dyn Api, runner: &dyn Runner) -> Result<(), String> // every Action except Lazygit, RefreshPrs and Quit
```

`Poller::cycle` fetches repos, then for each repo `prs(path, cached)`. `cached` is false on the first cycle, after `PRS_EVERY`, on `force_prs`, or when the cached reply has `prs: null`. Then it fetches the marks. A failed call keeps that call's last good value and sets `error` to the first failure's message. A repo-level `error` from `/api/repos` or `/api/prs` also goes to `error`. A cycle with no failure has `error: None`. The board comes from `build` with the kept values.

`rex::open_session` runs, with `runner`:

1. `rex api call session.list {}`. It takes the `session_id` of the first entry of `sessions` whose `label` equals `label`.
2. When none matches: `rex api call session.create <json>` with `{"label": label, "initial_windows": [{"window_label": window, "layout": {"block": {"flavor": "com.superlogical.terminal.shell", "label": window, "options": {"cwd": worktree}}}}]}`, and takes `session_id` from the reply.
3. `rex api call client.list {"kinds":["app"]}`. It skips clients with `connection_state == "lost"`, prefers `info.platform == "macos"`, and takes `client_id`.
4. `rex -C {client_id} do session.select session_id={session_id}`.

When no app client is found, it returns `Err("Rex session {label} exists, but no Rex app is connected")`.

`actions::run` maps `Open` to `api.open`, `Dismiss` to `api.dismiss`, `Board` to `runner.run("open", [open_link(worktree)])`, and `Rex` to `rex::open_session`. The label comes from `rex::label(author, row.org, row.repo, row.branch)`, and the window is the branch's last segment.

- [ ] **Step 1: Write the failing tests**

```rust
// core/src/link.rs — moved from jb, unchanged assertions
#[test]
fn the_link_carries_the_encoded_path()
// rex.rs, with a stub runner that records calls and returns canned stdout
#[test]
fn the_label_uses_the_last_branch_segment() // label("me","o","r","me/feat") == "me@o/r/feat"
#[test]
fn an_existing_session_is_selected_without_creating_one()
#[test]
fn a_missing_session_is_created_in_the_worktree() // create args hold "cwd": worktree and the label
#[test]
fn a_lost_client_is_skipped_and_macos_is_preferred()
#[test]
fn no_app_client_is_an_error()
// poll.rs, with a stub Api
#[test]
fn the_first_cycle_lists_prs_and_later_cycles_use_the_cache()
#[test]
fn a_null_cache_or_force_or_five_minutes_lists_prs()
#[test]
fn an_unreachable_server_keeps_the_last_board_and_reports_it()
#[test]
fn a_successful_cycle_clears_the_error()
// actions.rs
#[test]
fn board_opens_the_jam_board_link() // runner called with "open", ["jam-board://open?path=%2Fw"]
#[test]
fn open_and_dismiss_go_to_the_api()
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p jam-board-tui && cargo test -p jam-board-core link::`

- [ ] **Step 3: Move the link code, then implement `runner.rs`, `rex.rs`, `poll.rs` and `actions.rs`**

- [ ] **Step 4: Run the gates.** `jb`'s remaining tests and the moved link test pass.

---

### Task 7: Event loop, binary, install and docs

**Files:**
- Modify: `app/tui/src/main.rs` (replace the Task 2 placeholder and its FIXME)
- Create: `app/tui/src/run.rs`
- Modify: `app/justfile` (`deploy-board`)
- Modify: `README.md` (install section), `GLOSSARY.md` (entries from the spec's **Glossary**)

**Interfaces:**
- Consumes: everything above.
- Produces: `pub fn run(port: u16, user: String) -> Result<(), String>` in `run.rs`.

`main.rs` resolves the home folder, the port and the GitHub user. A missing user gives the error `~/.jam-factory/config.json has no githubUser`. On any config error, it prints `jam-board-tui: {error}` on stderr and exits with failure. Then it calls `run`.

`run`:

- Enters raw mode and the alternate screen. It installs a panic hook that restores the terminal, then calls the previous hook. It restores the terminal on every return.
- Starts a poll thread. The thread calls `Poller::cycle` every `POLL_EVERY`, or at once when it receives a refresh request on its channel. It sends each `Snapshot` to the UI thread.
- The UI loop draws, waits up to 250 ms for a key, and applies snapshots: `set_board`, and `set_error` with the snapshot's error.
- `Action::Quit` ends the loop. `Action::RefreshPrs` sends a refresh request. `Action::Lazygit` leaves the alternate screen and raw mode, runs `lazygit` with the worktree as its current folder, restores both, and clears the screen. A launch failure goes to `set_error`.
- Every other action runs `actions::run` on a short-lived thread. A failure comes back to `set_error`. After a successful `Dismiss`, the poll thread gets a refresh request without forcing PRs.

`deploy-board`, after copying `jb`, adds:

```bash
cargo build --release -p jam-board-tui
rm -f "$HOME/.local/bin/jam-board-tui"
cp target/release/jam-board-tui "$HOME/.local/bin/"
```

The README's install section names `jam-board-tui` next to `jb`. `GLOSSARY.md` gets the five entries from the spec, under **Jam Board**.

- [ ] **Step 1: Write the failing test** in `main.rs` or a small `config.rs`: `fn config(home: &Path) -> Result<(u16, String), String>`.

```rust
#[test]
fn a_config_without_github_user_is_an_error() // tempdir with .jam-factory/config.json {"repos": []} → Err containing "githubUser"
#[test]
fn a_config_with_github_user_gives_the_port_and_user() // {"githubUser":"me","port":9000,"repos":[]} → Ok((9000, "me"))
```

Check the config's port key in `jam_factory_store::root::resolve_port` before writing the second test.

- [ ] **Step 2: Run it to see it fail**

- [ ] **Step 3: Implement `config`, `main` and `run`. Update the justfile, README and glossary.**

- [ ] **Step 4: Run the gates, then build the release binary**

Run: the gates, then `cargo build --release -p jam-board-tui`.
Expected: all pass and the binary builds.
