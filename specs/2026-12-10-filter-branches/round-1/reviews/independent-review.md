NEEDS WORK

## Findings

1. **should-fix**: a reset dialog that opens during typing takes the query keys, so a `y` confirms `git reset --hard`.
   - **Location**: `app/tui/src/app.rs:287 (287-297)` (`set_outcome`). The routing is in `app.rs:329`.
   - **Rationale**: `set_outcome` opens `Dialog::Reset` whenever `self.dialog` is `None`. Before this change, the only free-text entry was the new-worktree dialog, and that guard covered it. The new typing mode is not a dialog, so the guard misses it. `App::key` sends keys to a dialog before the modal or the board. The reset dialog then takes the query keys, and `y` confirms it. `branch::reset` runs `git reset --hard`. `Check::Behind` covers a worktree with local changes, so those changes are lost. This breaks the requirement that keys go into the query while typing. The same applies to typing in the PRs modal. I rate it should-fix and not must-fix because it needs a race, and the user must type through a visible dialog. The result is still data loss.
   - **Evidence**: I added a probe test in a throwaway worktree. It presses `/`, types `rea`, calls `app.set_outcome(Outcome::ConfirmReset(reset()))`, then presses `d` and `y`. The `y` key returned `Some(ResetBranch(Reset { worktree: "/w/a", .. }))`. A real session gets there like this: press `R` on a dirty worktree, then press `/` and type `ready` before the fetch ends. `r e a d` go to the dialog, and `y` resets the branch.

2. **nit**: the PRs modal test suite does not pin that narrowing keeps the selected PR.
   - **Location**: `app.rs:425`.
   - **Mutation**: I replaced `move_pr(reselect_pr(modal.selected, &prs), &prs, delta)` with `move_pr(modal.selected, &prs, delta)`. All 204 existing lib tests passed. My probe caught it: select PR 8, type `/o`, and the selection jumps to PR 12. The code at head is correct. Only the test is missing.

3. **nit**: at 140 columns the worktree-row footer now cuts the last hint to `q`.
   - **Location**: `app/tui/src/ui.rs:31` (`KEYS`). The test moved to 160 columns at `ui.rs:1484`.
   - **Evidence**: the footer rendered at 140x32 (the default test size) reads `... / filter  ? help  q v0.1.5`. The test change matches the longer list, but it hides this cut at the old width.

4. **nit**: the footer does not list `/` on a main line of the Worktrees pane, and `/` works there.
   - **Location**: `ui.rs:49` (`MAIN_KEYS`).
   - **Detail**: with an applied filter, the row footer shows `esc dismiss`, but `Esc` removes the filter first (`app.rs:457`). The help page states both, so this is only a gap in the footer hints.

5. **nit**: commit `75f4e9c` describes the whole feature but adds only `filter.rs` and the module line. This only matters if the commits are not squashed.

## Questions

- In the PRs modal typing mode, `set_board` closes the modal when its repo leaves the board. `build` drops a repo whose poll has an error. The keys still being typed then go to `board_key` as single-key actions, such as `d` followed by `y`. This existed before for the modal, but free typing makes it more likely. Should the modal filter be guarded too, or is this rare enough to accept?

## Verification

- **Target**: `20286fb0c1967d8148c4b8f50623295f88ea59c0..490e3f9894e52343721e40d8189be50f15173e6d`. I reviewed head `490e3f9`, which is the checked-out HEAD, clean.
- **Commands at head**, with `rustup run 1.95.0`, scoped to `-p jam-board-tui`:
  - `cargo test`: 204 lib tests and 2 bin tests passed.
  - `cargo clippy --all-targets -- -D warnings`: clean.
  - `cargo fmt --check`: clean.
- **Probes**: I ran them in a throwaway worktree at `490e3f9`, created with `git worktree add --detach` in the scratchpad, with a separate target dir. Three probe tests gave these results:
  - reset race: failed. This confirms finding 1.
  - footer at 140 columns: failed. This confirms finding 3.
  - selection kept when narrowing: passed at head. It failed under the mutation in finding 2, and the existing suite missed that mutation.
  - I then removed the worktree. The checkout is unchanged.
- **Checks that passed**:
  - Matching follows the request. PRs match on `#number`, title and author. Rows also match on the branch, and the title falls back to the stats title.
  - `Ctrl+C` is handled before any routing.
  - Selection stays consistent after every filter change, and an empty list cannot panic in `move_selection`.
  - `GLOSSARY.md` defines **Filter**, as `AGENTS.md` asks.
  - Every changed file belongs to the task.
  - The changed help and footer test assertions follow the added keys and the new last help section.
