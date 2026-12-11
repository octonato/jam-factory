# Pane Layout Implementation Plan

> **For agentic workers:** Implement one task at a time. Steps use checkbox (`- [ ]`) syntax for tracking. Do not commit: the factory commits each task.

**Goal:** Give both Jam Board TUI panes one table with a header row, `org/repo` sections and the columns Rex · mark · Worktree · PR · Title · CI · Author · Status · Diff.

**Architecture:** The server adds a `merged` flag to each `/api/worktrees/stats` entry. The TUI poller reads those stats every 30 seconds and the Rex session labels every cycle, and `board::build` puts them on each `Row`. `Board` keeps flat, repo-ordered row lists, so `App` selection still indexes worktree rows only. `ui.rs` inserts the section header rows at draw time and maps the selected row to its table row.

**Tech Stack:** Rust, ratatui, serde, the `rex` CLI, git.

**Spec:** `factory:octonato/jam-factory/pane-layout/session-20261209-1857-3571819/spec.md`

## Global Constraints

- The TUI never runs `gh`. It adds only `GET /api/worktrees/stats` and `rex api call session.list`.
- `/api/worktrees/merged` and `/api/worktrees/remove` keep their behaviour.
- Rex calls run every 5-second poll cycle. Stats reads run on the first cycle, on `r`, and every 30 seconds.
- A failed Rex call or stats read never sets the footer error.
- Status order, first match wins: `draft`, `approved`, `review requested`, `to review`, `merged`, blank.
- CI text: `passing` green, `failing` red, `running` yellow, blank for `none`.
- Diff text: `+{additions}` green, a space, `−{deletions}` red (U+2212).
- Rex mark: green `▶`. Action mark: orange `●`, as today.
- Run `just check` and `just test` in `app/`. Both must pass.

## Review Focus

- A worktree with no stats entry yet (first cycle failed, or a new worktree): Title and Diff blank, Status not `merged`, no panic.
- A stats read that fails after a good one keeps the old entries of that repo.
- `rex` missing from `PATH`: no Rex marks, no footer error, the board still draws.
- The selection in the second section highlights the right table row, after its section header.
- An open PR whose stats entry says `merged: true` shows the PR status, never `merged`.

---

### Task 1: `merged` in `/api/worktrees/stats`

**Files:**
- Modify: `app/core/src/server/worktrees.rs` (`WorktreeStats`, `all_stats`, `stats`, new `holds_work`)

**Interfaces:**
- Produces: each entry of the `/api/worktrees/stats` reply holds `"merged": bool`.

- [ ] **Step 1: Write the failing tests** in the `tests` module of `worktrees.rs`. Use the existing helpers `main_checkout`, `add_worktree`, `commit_file`, `commit`, `squash_merge`, `git`, `stats_reply`.

```rust
/// The `merged` field of the stats entry of `folder` in the stats of `main`.
fn merged_stat(repos: &UserRepos, main: &Path, folder: &Path) -> Value { /* find the entry by path, return entry["merged"] */ }

#[test]
fn stats_merged_is_false_for_a_fresh_worktree() {
    // add_worktree(&main, "fresh"); commit(&main, "later main work");
    assert_eq!(merged_stat(&repos, &main, &fresh), json!(false));
}

#[test]
fn stats_merged_is_true_for_a_squash_merged_branch() {
    // commit_file in "fix", squash_merge(&main, "fix")
    assert_eq!(merged_stat(&repos, &main, &fix), json!(true));
}

#[test]
fn stats_merged_is_true_for_a_branch_merged_with_a_merge_commit() {
    // commit_file in "fix", commit(&main, "main work"),
    // git(&main, &["-c","user.name=t","-c","user.email=t@t","merge","-q","--no-ff","-m","merge fix","fix"])
    assert_eq!(merged_stat(&repos, &main, &fix), json!(true));
}

#[test]
fn stats_merged_is_false_for_an_unmerged_branch() {
    // commit_file in "fix", no merge
    assert_eq!(merged_stat(&repos, &main, &fix), json!(false));
}
```

Also update `stats_give_the_first_commit_and_the_lines_since_the_fork_point`: the expected entries gain `"merged": false` (`fix` is unmerged, `empty` is fresh).

- [ ] **Step 2: Run the tests and see them fail**

Run: `cargo test -p jam-board-core --lib worktrees::tests::stats` in `app/`
Expected: FAIL. The reply has no `merged` field.

- [ ] **Step 3: Implement**

- `WorktreeStats` gains `merged: bool`. The early return without a fork point sets it to `false`.
- `all_stats` passes `main: &Repo` and each `worktree: &Worktree` to `stats(main, worktree, base, runner)`.
- Add `fn holds_work(main: &Repo, worktree: &Worktree, runner: &dyn Runner) -> bool`. The tip is the branch, else the detached head, as in `is_merged`. For each target in `["HEAD", "@{upstream}"]`: true when `holds(dir, target, tip, runner)` and the tip's sha is not in `git rev-list --first-parent {target}`. False when no target matches or git fails. Run git with `GitMode::Safe` in the main checkout folder.
- `is_merged` and `holds` stay unchanged.

- [ ] **Step 4: Run the tests and see them pass**

Run: `cargo test -p jam-board-core --lib worktrees` in `app/`
Expected: PASS, the old tests included.

---

### Task 2: TUI data — stats, Rex labels, status on each row

**Files:**
- Modify: `app/tui/src/model.rs`, `app/tui/src/client.rs`, `app/tui/src/rex.rs`, `app/tui/src/board.rs`, `app/tui/src/poll.rs`, `app/tui/src/run.rs`
- Modify test fixtures only: `app/tui/src/app.rs`, `app/tui/src/ui.rs`, `app/tui/src/actions.rs` (new `Row` and `Pr` fields)

**Interfaces:**
- Consumes: Task 1's `merged` field.
- Produces, used by Task 3:

```rust
// model.rs
pub struct Pr { /* existing fields */ pub additions: u64, pub deletions: u64, #[serde(default)] pub review_requested: bool }
#[derive(Deserialize, Debug, Clone, PartialEq, Default)]
pub struct WorktreeStats { pub path: String, pub title: Option<String>, pub additions: Option<u64>, pub deletions: Option<u64>, #[serde(default)] pub merged: bool }
#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct StatsReply { pub worktrees: Vec<WorktreeStats> }

// client.rs, trait Api
fn stats(&self, main: &str) -> Result<StatsReply, String>; // GET /api/worktrees/stats?path={encoded main}, LIST_TIMEOUT

// rex.rs
pub fn session_labels(runner: &dyn Runner) -> Result<HashSet<String>, String>; // labels of session.list, unlabelled sessions skipped

// board.rs
pub struct Row { pub worktree, pub org, pub repo, pub branch, pub pr: Option<Pr>,
                 pub author: String, pub stats: Option<WorktreeStats>, pub marked: bool, pub rex: bool }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status { Draft, Approved, ReviewRequested, ToReview, Merged }
impl Row {
    pub fn status(&self) -> Option<Status>;
    pub fn title(&self) -> Option<&str>;        // PR title, else stats title
    pub fn lines(&self) -> Option<(u64, u64)>;  // PR counts, else stats counts when both are known
}
pub fn build(repos: &[Repo], prs: &HashMap<String, Vec<Pr>>, stats: &HashMap<String, WorktreeStats>,
             marks: &Marks, rex: &HashSet<String>, user: &str) -> Board;

// poll.rs
pub const STATS_EVERY: Duration = Duration::from_secs(30);
pub fn cycle(&mut self, api: &dyn Api, runner: &dyn Runner, now: Instant, force: bool) -> Snapshot;
```

`stats` in `build` is keyed by worktree path. `Row.author` is the PR author in the Reviews pane and `user` in the My work pane. `Row.rex` is true when `rex` holds `rex::label(&row.author, &row.org, &row.repo, &row.branch)`. `App::author` returns `row.author.clone()`.

- [ ] **Step 1: Write the failing tests**

`board.rs`:
- `status_follows_the_spec_order`: a draft PR that is also approved → `Draft`; approved non-draft with a review request → `Approved`; review requested → `ReviewRequested`; `Review::ChangesRequested` without request → `ToReview`; no PR with `merged: true` stats → `Merged`; no PR, no stats → `None`; open PR with `merged: true` stats → `ToReview`.
- `title_and_lines_fall_back_to_the_stats`: PR row gives the PR title and `(pr.additions, pr.deletions)`; row without PR gives the stats title and counts; stats with `additions: None` gives `lines() == None`; no stats gives `title() == None`.
- `rows_carry_author_stats_and_rex`: a My work row without PR has `author == USER`; a Reviews row has the PR author; `rex` is true only for the row whose label is in the set (`"me@o/r/a"`, `"alice@o/r/f"`).

`rex.rs`:
- `session_labels_lists_the_labels`: reply `{"sessions":[{"session_id":"s1","label":"me@o/r/a"},{"session_id":2}]}` gives `{"me@o/r/a"}`.
- `session_labels_fail_on_a_bad_reply`: `"not json"` gives `Err`.

`client.rs`:
- `stats_parse_the_reply`: the stub serves `{"worktrees":[{"path":"/w/a","title":"feat: a","additions":3,"deletions":1,"merged":true}]}`. The request starts with `GET /api/worktrees/stats?path=%2Fm HTTP/1.1`.
- `prs_parse_ci_and_review` also checks `additions`, `deletions` and `reviewRequested`.

`poll.rs` (extend `StubApi` with `stats`, `stats_error` and a `stats` call record; add a stub `Runner` with a `session.list` reply, an error mode and a call count):
- `stats_are_read_on_the_first_cycle_on_force_and_every_30_seconds`: cycles at `t0`, `t0+5s`, `t0+30s`, and `t0+31s` with `force` → `stats` calls at 1st, 3rd and 4th cycle only.
- `a_failed_stats_read_keeps_the_last_stats_and_sets_no_error`: good read, then `stats_error` at the next due cycle → the row keeps its stats, `snapshot.error == None`.
- `rex_runs_every_cycle_and_a_failure_sets_no_error`: runner called once per cycle; when it fails, every `row.rex` is false and `snapshot.error == None`.

- [ ] **Step 2: Run the tests and see them fail**

Run: `cargo test -p jam-board-tui` in `app/`
Expected: FAIL to compile on the new names.

- [ ] **Step 3: Implement the interfaces above.** In `run.rs`, the poll thread passes `&SystemRunner` to `cycle`, and the `r` refresh sets `force`. Update every test fixture that builds `Pr` or `Row`.

- [ ] **Step 4: Run the tests and see them pass**

Run: `cargo test -p jam-board-tui` in `app/`
Expected: PASS. The existing `ui.rs` tests still pass, since the drawing has not changed yet.

---

### Task 3: The table layout and the glossary

**Files:**
- Modify: `app/tui/src/ui.rs`
- Modify: `GLOSSARY.md` (TUI section, after **Action mark**)

**Interfaces:**
- Consumes: `Row`, `Row::status`, `Row::title`, `Row::lines`, `Status` from Task 2.

- [ ] **Step 1: Write the failing tests** in `ui.rs`. Render on a 140×24 `TestBackend`. Give the `board()` fixture two repos in `mine` (`octonato/jam-factory` with two rows, `akka/sdk` with one) and one row in `reviews`.

- `both_panes_show_the_header_row`: each pane has a line with `Worktree`, `PR`, `Title`, `CI`, `Author`, `Status`, `Diff`, in that order.
- `rows_sit_under_their_section_header`: the line with `octonato/jam-factory` comes before both of its branch lines, and `akka/sdk` comes after them. Each branch starts 2 columns right of its section header text.
- `cells_show_the_spec_texts`: a PR row shows `#212`, the title, `passing`, the author, `draft`, `+120 −12`. A row without PR shows the stats title, `octonato` as author and the stats counts. A failing PR shows `failing`; a pending one `running`.
- `status_texts`: rows show `approved`, `review requested`, `to review` and `merged` for the matching rows.
- `rex_mark_comes_before_the_action_mark`: on a row with both, `column(line, "▶") < column(line, "●")`, and both come before the branch.
- `the_selection_skips_section_headers`: with the second section's row selected (press `Down` twice in My work), the reversed line holds that row's branch, not a section header. Read the style of the buffer cells to find the reversed line.
- `columns_align_across_sections`: `PR` header, `#212` and the `akka/sdk` row's PR number start at the same column.
- Drop the old `rows_show_mark_repo_branch_and_pr` test. Keep the loading, empty, footer, error and quit tests.

- [ ] **Step 2: Run the tests and see them fail**

Run: `cargo test -p jam-board-tui ui::` in `app/`
Expected: FAIL.

- [ ] **Step 3: Implement**

- One function `row_cells(row: &Row) -> Vec<Span<'static>>` for both panes, nine cells in the spec order. Drop `mine_cells`, `review_cells`, `draft` and `review`.
- `fn section_cells(org: &str, repo: &str) -> Vec<Span<'static>>`: nine cells, `org/repo` in cyan bold at index 2, others blank.
- `fn table_rows(rows: &[Row]) -> (Vec<Vec<Span>>, Vec<usize>)`: the section and worktree rows in order, plus the table index of each worktree row. A new section starts when `(org, repo)` changes.
- `widths` takes the header cells and every row's cells. The Title column (`TITLE_COLUMN = 4`) is `Fill(1)`. Section rows count only toward column 2.
- The `Table` gets `.header(...)` in bold. The selected index is `table_index[app.selected(pane)]`.
- Add the two glossary entries from the spec's **Glossary** section to `GLOSSARY.md`.

- [ ] **Step 4: Run the tests and the checks**

Run: `just check` and `just test` in `app/`
Expected: both pass.
