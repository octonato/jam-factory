## Review: filter the Worktrees pane and the PRs modal (20286fb..490e3f9)

I reviewed the whole diff in one pass, plus the code around it: `set_outcome`, the dialog routing, `Board::items`, `branch::check` and `branch::reset`, the footer, and odeck's filter for comparison. Results on the checkout: `cargo test -p jam-board-tui` passes (204 + 2 tests), and `cargo fmt --check` and `cargo clippy --all-targets -D warnings` are clean. I ran the probes and mutations on a `git archive` copy in the scratchpad. The checkout is untouched (`git status` is clean).

### Strengths
- `app/tui/src/filter.rs` is a small, pure module. `Filter::type_key` returns a `Typed` enum, and the matchers have their own unit tests. Both list owners share it.
- Typing mode returns early in both `board_key` and `modal_key`, and `Ctrl+C` is checked before either. So every action key goes into the query, and the tests check this for most keys.
- The selection logic is reused, not copied. `reselect`, `reselect_pr` and `move_pr` now take the filtered list, and every path that changes the filter calls `reselect_panes`. This guards the `items.len() - 1` in `move_selection`.
- The filter survives new boards, focus changes and hidden toggles. The tests cover each of these, plus the empty-result case.
- The modal title shows `(shown/total)`, and the empty texts change to "No matching …". `GLOSSARY.md` defines **Filter** as `AGENTS.md` requires.
- It matches odeck's model (`capturing`/committed, `/` re-enters typing, `Esc` clears).

### Issues

#### Critical (Must Fix)

**1. A Reset dialog can open while the user types a query, and a typed `y` confirms `git reset --hard`.**
- Where: `app/tui/src/app.rs:287 (287-297)` (`set_outcome`), with the typing modes at `app.rs:432` and `app.rs:402`.
- What's wrong: `R` starts an async `CheckBranch`. `branch::check` returns `Behind` when HEAD differs from upstream or the worktree has uncommitted changes. `set_outcome` then opens `Dialog::Reset` whenever `self.dialog.is_none()`. A typing filter is not a dialog, so the guard does not apply. `key()` sends keys to the dialog before the filter. Reset's confirm key is `y`, and `branch::reset` runs `git reset --hard <upstream>`.
- Why it matters: before this change, `y` had no meaning outside a dialog, so nobody pressed it there. Typing mode now invites free text that contains `y`. Scenario:
  1. Press `R` on a worktree with uncommitted changes.
  2. While `git fetch` runs, press `/` and type `retry`.
  3. The dialog appears after `ret`, `r` keeps it open, and `y` resets the worktree.

  The uncommitted changes are lost. The same applies to the PRs modal filter.
- Evidence: a probe test on the copy passes. After `R`, `/`, `ret` and `set_outcome(ConfirmReset(reset()))`, pressing `r` returns `None` and then `y` returns `Some(Action::ResetBranch(reset()))`.
- How likely: it needs a race, but the result is lost work.
- Fix: open the Reset dialog only when no dialog is open and neither filter is in typing mode. That matches the existing "drop it when a dialog is open" behaviour. Add a test for it.

#### Important (Should Fix)

**2. No test pins the PR selection when the modal list narrows.**
- Where: `app.rs:425` and `app.rs:205`.
- What's wrong: two mutations pass all 204 existing tests:
  - Mutation 1: `move_pr(reselect_pr(modal.selected, &prs), &prs, delta)` → `move_pr(modal.selected, &prs, delta)` in `modal_key`.
  - Mutation 2: `shown_prs(board.repo(..)?, modal.filter.as_ref())` → `shown_prs(.., None)` in `set_board`.
- Why it matters: under either mutation, the selected index points at a different PR than before.
  - Mutation 1: select #8, type `o`. The list becomes `[8, 12]` and the selection jumps to #12. `c` would check out the wrong PR.
  - Mutation 2: `a_new_board_keeps_the_prs_modal_filter_and_its_pr` (`app.rs:2232`) only works because the filtered and unfiltered positions happen to agree.
- Evidence: my probe for mutation 1 fails (`left: Some(1) right: Some(0)`), and every original test passes under both mutations.
- Fix: add two tests.
  - Select #8, type `o`, and expect index 0.
  - Apply `o` with #8 selected, push a board where #7 is still present, and expect #8 to stay selected.

#### Minor (Nice to Have)

**3. While a filter is applied, the footer labels `Esc` wrongly and sometimes omits `/`.**
- Where: `app/tui/src/ui.rs:31` (`KEYS`), `ui.rs:49` (`MAIN_KEYS`), `ui.rs:59` (`MODAL_KEYS`).
- `Esc` labels: the Worktrees footer still says `esc dismiss` and the modal footer says `esc close`. In both places, `Esc` removes the filter instead. A user who presses `Esc` to dismiss a mark loses the filter instead.
- Missing `/`: with a main line selected in the Worktrees pane, the footer shows `MAIN_KEYS`, which has no `/`, yet `/` works there.
- Odeck has the same `Esc` labelling, so this is low priority.

**4. Adding `/ filter` cuts the footer tail at common widths, and the footer test was widened to hide it.**
- Where: `ui.rs:43`, and the test at `ui.rs:1484` (width changed from 140 to 160).
- Probe output:
  - At 140 columns, the footer ends `… / filter  ? help  q v0.1.5`, so "quit" is cut.
  - At 120 columns, it ends at `⌘r reload`, so `/ filter` does not show at all.
- Fix: move `/ filter` earlier in `KEYS`, or shorten the list.

### Questions (design, not findings)
- After narrowing, a lost selection falls back to the same index. With several repos matching, that can be a main line, so `Enter` then opens the PRs modal instead of Rex. Should it snap to the first worktree row, as odeck does on commit?
- Should the Worktrees filter also match the repo name (`org/repo`)? The main line shows it, but the spec does not list it.

### Declined to judge
- Repo or org names not matched in the Worktrees pane: the spec lists the fields (number, title, author, branch).
- PR branch not matched in the modal: the spec lists only number, title and author.
- The filter bar does not show while the board is "Loading…": this only happens before the first board, which now arrives at once.
- Holding Backspace deletes only one character: `key()` drops `Repeat` events. This predates the change, and the new-worktree name dialog behaves the same.
- No cursor movement (Left, Right, Delete) in the query: not in the spec, and the name dialog has none either.
- `Esc` in the Repos pane does not clear the Worktrees filter: the spec ties the filter to the Worktrees pane.
- Long queries are cut off in the bar: cosmetic only.
- The footer overflowing at widths of 131 columns or less: this predates the change (`? help` was already cut there).

### Assessment

**Ready to merge?** With fixes

**Reasoning:** The feature meets the spec and is well tested. But the new typing mode lets a typed `y` confirm an async Reset dialog, which runs `git reset --hard`, so add the one-line guard in `set_outcome` first. Also add the two tests for the PR selection.
