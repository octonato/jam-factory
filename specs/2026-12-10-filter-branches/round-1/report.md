# Verify: 20286fb..490e3f9

- target: 20286fb..490e3f9
- repo: /Users/renato/Sources/octonato/jam-factory/filter-branches
- branch: octonato/filter-branches
- head: 490e3f9
- pr: none
- run: factory:octonato/jam-factory/filter-branches/session-20261210-1938-43af7c9/round-1/

## Reviewers

- jam:independent-reviewer: 1057 changed lines
- superpowers:requesting-code-review: 1057 changed lines

## Findings

### F1: A Reset dialog that opens during filter typing takes the typed keys, so `y` runs `git reset --hard`
- severity: **must-fix**
- location: app/tui/src/app.rs:292
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

`set_outcome` opens `Dialog::Reset` whenever no dialog is open. The new typing mode of the Worktrees filter and the PRs modal filter is not a dialog, so this guard misses it. `App::key` sends keys to a dialog before the modal or the board (app.rs:329), so the rest of the query goes to the Reset dialog, and a typed `y` confirms it.

**Evidence:** Press `R` on a worktree with uncommitted changes. `branch::check` returns `Behind` for a dirty worktree (app/tui/src/branch.rs:55). Before `git fetch` ends, press `/` and type `ready`. The dialog opens after `rea`. `d` keeps it open, and `y` returns `Action::ResetBranch`. `branch::reset` then runs `git reset --hard <upstream>` (branch.rs:73), and the uncommitted changes are lost. Both reviewers wrote a probe test for this path. After `/`, `rea` and `set_outcome(Outcome::ConfirmReset(reset()))`, a further key kept the dialog open, and `y` returned `Some(Action::ResetBranch(..))`. Typing in the PRs modal filter takes the same path (app.rs:402).

**Suggested fix:** In `set_outcome`, open the Reset dialog only when no dialog is open and neither filter is in typing mode. This extends the existing rule that drops the outcome while a dialog is open. Add a test for each filter: start typing, send `ConfirmReset`, and assert that no dialog opens and that `y` goes into the query.

### F2: No test pins the selected PR when the modal filter narrows the list
- severity: **should-fix**
- location: app/tui/src/app.rs:425
- source: **superpowers:requesting-code-review, jam:independent-reviewer**

The code at head keeps the selected PR when the filter changes or a new board arrives. No test fails when that logic breaks. A regression that makes `c` check out the wrong PR would pass the suite.

**Evidence:** Two mutations pass all 204 lib tests.
- Mutation 1 (app.rs:425): replace `move_pr(reselect_pr(modal.selected, &prs), &prs, delta)` with `move_pr(modal.selected, &prs, delta)`. Select #8 among #7, #8 and #12, then type `/o`. The list becomes #8 and #12, and the selection jumps to #12. `c` then checks out #12. Both reviewers ran this mutation, and a probe test caught it (`left: Some(1) right: Some(0)`).
- Mutation 2 (app.rs:205): pass `None` instead of `modal.filter.as_ref()` to `shown_prs` in `set_board`. `a_new_board_keeps_the_prs_modal_filter_and_its_pr` (app.rs:2232) still passes. Every PR in its boards matches `o`, so the filtered and unfiltered positions agree.

**Suggested fix:** Add two tests. First, select #8, type `/o`, and expect index 0 on #8. Second, apply `o` with #8 selected, push a board that still holds #7, and expect index 0 on #8.

### F3: The footer labels `Esc` wrongly while a filter is applied
- severity: **nit**
- location: app/tui/src/ui.rs:41
- source: **superpowers:requesting-code-review, jam:independent-reviewer**

With an applied filter, the worktree-row footer still shows `esc dismiss`, and the modal footer shows `esc close` (ui.rs:64). In both places `Esc` removes the filter first (app.rs:457 and app.rs:403). A user who presses `Esc` to dismiss a mark loses the filter, and the mark stays. The help page states the real order.

**Suggested fix:** In `key_list`, show `esc clear` instead of `esc dismiss` or `esc close` while the shown filter is applied.

### F4: `/ filter` pushes `q quit` out of the footer at 140 columns
- severity: **nit**
- location: app/tui/src/ui.rs:43
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

The worktree-row key list grows from 127 to 137 columns. At 140 columns, the footer has 132 columns next to the version, so it ends `/ filter  ? help  q v0.1.5`. The change moved `the_footer_shows_the_keys_and_the_version` from 140 to 160 columns (ui.rs:1483), so no test shows this cut. The footer already overflowed at 131 columns or less before the change.

**Suggested fix:** Shorten the list or its labels so it fits in 140 columns again, and keep the test at that width.

### F5: The footer omits `/` on a main line of the Worktrees pane
- severity: **nit**
- location: app/tui/src/ui.rs:49
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

`/` starts the filter on any line of the Worktrees pane, including a main line (app.rs:451). The change added `/ filter` to `KEYS` and `MODAL_KEYS`, but not to `MAIN_KEYS`. A user on a main line does not see the key in the footer.

**Suggested fix:** Show `/ filter` on a main line of the Worktrees pane only. `MAIN_KEYS` also serves the Repos pane, where `/` does nothing. So it needs a second list or a pane check in `key_list`.

## Dropped

- F6: Commit `75f4e9c` describes the whole feature but adds only `filter.rs`: fails rule 4: it names no failure in the code. The repository's `AGENTS.md` sets no rule for commit messages, and the repository has no `CLAUDE.md`.

## Open questions

- Q1 (F1): When a Reset outcome arrives during filter typing, should the TUI drop it, as it does while a dialog is open, or hold it until the user applies or removes the filter? If the TUI drops it, the `R` press ends with no dialog and no notice.
- Q2 (F1): `set_board` closes the PRs modal when its repo leaves the board. `build` drops a repo whose poll has an error (app/tui/src/board.rs:185). Keys the user is still typing then reach `board_key` as single-key actions, such as `d` then `y`. This path existed before, but free typing makes it more likely. Should the modal filter guard it too, or is it rare enough to accept?
- Q3: After narrowing, a lost Worktrees selection falls back to the same index (app.rs:717). With several repos matching, that index can land on a main line, and `Enter` then opens the PRs modal instead of Rex. Should the selection snap to the first worktree row instead?
- Q4: Should the Worktrees filter also match the repo name (`org/repo`)? The main line shows it, but the spec lists only the number, title, author and branch.
