# Tasks: session-20261209-1857-3571819

### T1: `merged` in `/api/worktrees/stats`
- source: plan task 1
- status: done
- commit: .@e954fad

Read `plan.md`, section **Task 1: `merged` in `/api/worktrees/stats`**, and the **Global Constraints** and **Review Focus** sections. Implement it as written.

**Files:** Modify `app/core/src/server/worktrees.rs` (`WorktreeStats`, `all_stats`, `stats`, new `holds_work`).

**Produces:** each entry of the `/api/worktrees/stats` reply holds `"merged": bool`.

1. Write failing tests in the `tests` module of `worktrees.rs`, with the helpers `main_checkout`, `add_worktree`, `commit_file`, `commit`, `squash_merge`, `git`, `stats_reply`. Add a helper `merged_stat(repos, main, folder) -> Value` that returns the `merged` field of the entry of `folder`. Tests:
   - `stats_merged_is_false_for_a_fresh_worktree`: add worktree `fresh`, commit on main → `false`.
   - `stats_merged_is_true_for_a_squash_merged_branch`: commit a file in `fix`, `squash_merge(&main, "fix")` → `true`.
   - `stats_merged_is_true_for_a_branch_merged_with_a_merge_commit`: commit a file in `fix`, commit on main, `git merge -q --no-ff -m "merge fix" fix` in main (with `-c user.name=t -c user.email=t@t`) → `true`.
   - `stats_merged_is_false_for_an_unmerged_branch`: commit a file in `fix`, no merge → `false`.
   - Update `stats_give_the_first_commit_and_the_lines_since_the_fork_point`: both expected entries gain `"merged": false`.
2. Run `cargo test -p jam-board-core --lib worktrees::tests::stats` in `app/`. Expect a failure: no `merged` field.
3. Implement:
   - `WorktreeStats` gains `merged: bool`. The early return without a fork point sets it to `false`.
   - `all_stats` passes `main: &Repo` and each `worktree: &Worktree` to `stats(main, worktree, base, runner)`.
   - Add `fn holds_work(main: &Repo, worktree: &Worktree, runner: &dyn Runner) -> bool`. The tip is the branch, else the detached head, as in `is_merged`. For each target in `["HEAD", "@{upstream}"]`: true when `holds(dir, target, tip, runner)` and the tip's sha is not in `git rev-list --first-parent {target}`. False when no target matches or git fails. Run git with `GitMode::Safe` in the main checkout folder.
   - `is_merged` and `holds` stay unchanged. `/api/worktrees/merged` and `/api/worktrees/remove` keep their behaviour.
4. Run `cargo test -p jam-board-core --lib worktrees` in `app/`. Expect a pass, old tests included. Run `just check` in `app/`.

### T2: TUI data — stats, Rex labels, status on each row
- source: plan task 2
- status: done
- commit: .@8d8f55f

Read `plan.md`, section **Task 2: TUI data — stats, Rex labels, status on each row**, and the **Global Constraints** and **Review Focus** sections. Implement it as written.

**Files:** Modify `app/tui/src/model.rs`, `client.rs`, `rex.rs`, `board.rs`, `poll.rs`, `run.rs`. Update test fixtures in `app.rs`, `ui.rs`, `actions.rs` for the new `Row` and `Pr` fields.

**Interfaces it produces:**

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

- `stats` in `build` is keyed by worktree path.
- `Row.author` is the PR author in the Reviews pane and `user` in the My work pane.
- `Row.rex` is true when `rex` holds `rex::label(&row.author, &row.org, &row.repo, &row.branch)`.
- `App::author` returns `row.author.clone()`.
- Status order, first match wins: `Draft` (PR is a draft), `Approved` (review is `Approved`), `ReviewRequested` (`review_requested`), `ToReview` (any other open PR), `Merged` (no open PR and stats `merged`), else `None`.
- Stats are read on the first cycle, on `force`, and when `STATS_EVERY` has passed since the last read. A failed read keeps the last stats of that repo and sets no snapshot error.
- `session_labels` runs every cycle. A failure gives an empty set and sets no snapshot error.
- The TUI never runs `gh`.

1. Write failing tests:
   - `board.rs`: `status_follows_the_spec_order` (draft + approved → `Draft`; approved with a request → `Approved`; requested → `ReviewRequested`; `ChangesRequested` without request → `ToReview`; no PR + `merged` stats → `Merged`; no PR, no stats → `None`; open PR + `merged` stats → `ToReview`). `title_and_lines_fall_back_to_the_stats` (PR row gives PR title and counts; no-PR row gives stats title and counts; stats with `additions: None` → `lines() == None`; no stats → `title() == None`). `rows_carry_author_stats_and_rex` (My work row without PR has `author == USER`; Reviews row has the PR author; `rex` true only for labels `"me@o/r/a"` and `"alice@o/r/f"`).
   - `rex.rs`: `session_labels_lists_the_labels` (reply `{"sessions":[{"session_id":"s1","label":"me@o/r/a"},{"session_id":2}]}` → `{"me@o/r/a"}`). `session_labels_fail_on_a_bad_reply` (`"not json"` → `Err`).
   - `client.rs`: `stats_parse_the_reply` (stub serves `{"worktrees":[{"path":"/w/a","title":"feat: a","additions":3,"deletions":1,"merged":true}]}`; request starts with `GET /api/worktrees/stats?path=%2Fm HTTP/1.1`). Extend `prs_parse_ci_and_review` to check `additions`, `deletions` and `reviewRequested`.
   - `poll.rs` (extend `StubApi` with `stats`, `stats_error` and a `stats` call record; add a stub `Runner` with a `session.list` reply, an error mode and a call count): `stats_are_read_on_the_first_cycle_on_force_and_every_30_seconds` (cycles at t0, t0+5s, t0+30s, t0+31s with force → stats calls on cycles 1, 3 and 4 only). `a_failed_stats_read_keeps_the_last_stats_and_sets_no_error`. `rex_runs_every_cycle_and_a_failure_sets_no_error`.
2. Run `cargo test -p jam-board-tui` in `app/`. Expect a compile failure on the new names.
3. Implement the interfaces. In `run.rs`, the poll thread passes `&SystemRunner` to `cycle`, and the `r` refresh sets `force`. Update every test fixture that builds `Pr` or `Row`.
4. Run `cargo test -p jam-board-tui` in `app/`. Expect a pass; the existing `ui.rs` tests still pass. Run `just check` in `app/`.

### T3: The table layout and the glossary
- source: plan task 3
- status: done
- commit: .@1f9a8a1

Read `plan.md`, section **Task 3: The table layout and the glossary**, and the **Global Constraints** and **Review Focus** sections. Read `spec.md`, sections **Layout**, **Columns**, **Status** and **Glossary**. Implement it as written.

**Files:** Modify `app/tui/src/ui.rs` and `GLOSSARY.md` (TUI section, after **Action mark**).

**Consumes:** `Row`, `Row::status`, `Row::title`, `Row::lines`, `Status` from T2.

Columns, in order: Rex mark (green `▶` or blank), action mark (orange `●` or blank), `Worktree` (two spaces + branch), `PR` (`#{number}` or blank), `Title` (`Row::title` or blank; fills the free width), `CI` (`passing` green, `failing` red, `running` yellow, blank for none), `Author` (`row.author`), `Status` (`draft`, `approved`, `review requested`, `to review`, `merged` or blank), `Diff` (`+{a}` green, space, `−{d}` red with U+2212, or blank). The first two columns have no header text.

1. Write failing tests in `ui.rs`. Render on a 140×24 `TestBackend`. Give the `board()` fixture two repos in `mine` (`octonato/jam-factory` with two rows, `acme/foo` with one) and one row in `reviews`.
   - `both_panes_show_the_header_row`: each pane has a line with `Worktree`, `PR`, `Title`, `CI`, `Author`, `Status`, `Diff`, in order.
   - `rows_sit_under_their_section_header`: `octonato/jam-factory` comes before both of its branch lines, `acme/foo` after them. Each branch starts 2 columns right of its section header text.
   - `cells_show_the_spec_texts`: a PR row shows `#212`, its title, `passing`, its author, `draft`, `+120 −12`. A row without PR shows the stats title, `octonato` as author and the stats counts. A failing PR shows `failing`; a pending one `running`.
   - `status_texts`: rows show `approved`, `review requested`, `to review` and `merged`.
   - `rex_mark_comes_before_the_action_mark`: on a row with both, `column(line, "▶") < column(line, "●")`, both before the branch.
   - `the_selection_skips_section_headers`: select the second section's row (`Down` twice in My work). The reversed line holds that row's branch, not a section header. Find the reversed line from the buffer cell styles.
   - `columns_align_across_sections`: the `PR` header, `#212` and the `acme/foo` row's PR number start at the same column.
   - Drop `rows_show_mark_repo_branch_and_pr`. Keep the loading, empty, footer, error and quit tests.
2. Run `cargo test -p jam-board-tui ui::` in `app/`. Expect a failure.
3. Implement:
   - `row_cells(row: &Row) -> Vec<Span<'static>>` for both panes, nine cells in order. Drop `mine_cells`, `review_cells`, `draft` and `review`.
   - `section_cells(org: &str, repo: &str) -> Vec<Span<'static>>`: nine cells, `org/repo` in cyan bold at index 2, the rest blank.
   - `table_rows(rows: &[Row]) -> (Vec<Vec<Span>>, Vec<usize>)`: section and worktree rows in order, plus the table index of each worktree row. A section starts when `(org, repo)` changes.
   - `widths` takes the header cells and every row's cells. `TITLE_COLUMN = 4` is `Fill(1)`. Section rows count only toward column 2.
   - The `Table` gets a bold `.header(...)`. The selected index is `table_index[app.selected(pane)]`.
   - Add to `GLOSSARY.md`, after **Action mark**: `**Rex mark**: The green ▶ on a Jam Board TUI row whose worktree has a Rex session.` and `**PR status**: The Status column of a Jam Board TUI row: draft, approved, review requested, to review or merged.` Use backticks around `▶` and the status values, as the spec does.
4. Run `just check` and `just test` in `app/`. Both must pass.

### T4: Each stats read writes new loose git objects
- source: round 1 F1
- status: done
- commit: .@5b5119e

**Problem:** The stats route now computes `merged` with `holds_work`. For a worktree whose tip is not an ancestor of the target, `holds` falls through to `squashed`, which runs `git commit-tree` in the main checkout. The commit carries the current time, so each read writes a new unreachable object, once for `HEAD` and once for `@{upstream}`. The TUI now reads this route every 30 s (app/tui/src/poll.rs:33). With an upstream, one unmerged worktree adds about 5,760 loose objects a day, which passes `gc.auto` (6,700).

**Evidence:** A probe test made one unmerged worktree and called `stats_reply` three times, 1.1 s apart: loose objects grew from 5 to 8.

**Location:** app/core/src/server/worktrees.rs:129 (`stats` → `holds_work` → `holds` → `squashed`, the `commit-tree` call near worktrees.rs:463).

**Suggested fix:** Stop writing a new object on each read. Make the squash commit deterministic: run `commit-tree` with `GIT_AUTHOR_DATE` and `GIT_COMMITTER_DATE` set to the tip's commit date, so repeat calls write the same object. Add a test that calls the stats route twice on an unmerged worktree and checks that the count of loose objects (`git count-objects`) does not grow on the second call. Keep `/api/worktrees/merged` and `/api/worktrees/remove` behaving as before.

### T5: No test covers the `@{upstream}` target of `holds_work`
- source: round 1 F2
- status: done
- commit: .@0a4ac1d

**Problem:** The four `stats_merged_*` tests build a main checkout with no upstream. No test checks the `@{upstream}` target. That target is how a PR merged on GitHub shows `merged` after a fetch and before a pull.

**Evidence:** Changing the targets of `holds_work` to `["HEAD"]` leaves all 31 `server::worktrees` tests green.

**Location:** app/core/src/server/worktrees.rs:427 (`holds_work`).

**Suggested fix:** Add two stats tests with an upstream, set up with the `track_remote` helper as in `removes_a_worktree_merged_into_the_upstream_only`:
- `stats_merged_is_false_for_a_fresh_worktree_when_the_upstream_is_ahead`: a fresh worktree stays `merged: false` when the upstream has new commits.
- `stats_merged_is_true_for_a_branch_squash_merged_into_the_upstream_only`: a branch squash-merged only into the upstream shows `merged: true`.
Check that the second test fails when `holds_work` checks only `HEAD`.

### T6: The Rex poll starts a missing Rex server
- source: round 1 F5
- status: done
- commit: .@036bfcb

**Problem:** `session_labels` runs `rex api call session.list` with the default flags. The poller runs it every 5 s (app/tui/src/poll.rs:130). The `rex` CLI starts a missing local server by default. So opening the TUI with no Rex server starts one, and a server the user stops comes back within 5 s.

**Evidence:** `rex api call --help` prints `--autostart         start a missing local server (default true)`. `call` (app/tui/src/rex.rs:207) passes only `api call {method} {args}`.

**Location:** app/tui/src/rex.rs:115 (`session_labels`).

**Suggested fix:** Pass `--autostart=false` in `session_labels` only. Keep the default for `open_session`, which `t` uses and which should start a server. Put the flag after the first three args, so the poll test's `args[..3]` check still holds. Extend `session_labels_lists_the_labels` to check that the call holds `--autostart=false`, and check that `open_session`'s calls do not.
