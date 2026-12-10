# Deferred: session-20261210-1938-43af7c9

### E1: The footer labels `Esc` wrongly while a filter is applied
- round: 1 (F3)
- location: app/tui/src/ui.rs:41
- issue: none

With an applied filter, the worktree-row footer still shows `esc dismiss`, and the modal footer shows `esc close` (ui.rs:64). In both places `Esc` removes the filter first (app.rs:457 and app.rs:403). A user who presses `Esc` to dismiss a mark loses the filter, and the mark stays. The help page states the real order.

**Suggested fix:** In `key_list`, show `esc clear` instead of `esc dismiss` or `esc close` while the shown filter is applied.

### E2: `/ filter` pushes `q quit` out of the footer at 140 columns
- round: 1 (F4)
- location: app/tui/src/ui.rs:43
- issue: none

The worktree-row key list grows from 127 to 137 columns. At 140 columns, the footer ends `/ filter  ? help  q v0.1.5`. The change moved `the_footer_shows_the_keys_and_the_version` from 140 to 160 columns (ui.rs:1483), so no test shows this cut.

**Suggested fix:** Shorten the list or its labels so it fits in 140 columns again, and keep the test at that width.

### E3: The footer omits `/` on a main line of the Worktrees pane
- round: 1 (F5)
- location: app/tui/src/ui.rs:49
- issue: none

`/` starts the filter on any line of the Worktrees pane, including a main line (app.rs:451). `MAIN_KEYS` has no `/ filter`, so a user on a main line does not see the key.

**Suggested fix:** Show `/ filter` on a main line of the Worktrees pane only. `MAIN_KEYS` also serves the Repos pane, where `/` does nothing, so it needs a second list or a pane check in `key_list`.

### E4: Drop or hold a Reset outcome that arrives during filter typing
- round: 1 (Q1)
- location: app/tui/src/app.rs:292
- issue: none

When a Reset outcome arrives during filter typing, should the TUI drop it, as it does while a dialog is open, or hold it until the user applies or removes the filter? If the TUI drops it, the `R` press ends with no dialog and no notice.

**Suggested fix:** none given.

### E5: Guard keys typed after the PRs modal closes on a failed poll
- round: 1 (Q2)
- location: app/tui/src/app.rs:205
- issue: none

`set_board` closes the PRs modal when its repo leaves the board. `build` drops a repo whose poll has an error (app/tui/src/board.rs:185). Keys the user is still typing then reach `board_key` as single-key actions, such as `d` then `y`. This path existed before, but free typing makes it more likely.

**Suggested fix:** none given.

### E6: A narrowed Worktrees selection can land on a main line
- round: 1 (Q3)
- location: app/tui/src/app.rs:717
- issue: none

After narrowing, a lost Worktrees selection falls back to the same index. With several repos matching, that index can land on a main line, and `Enter` then opens the PRs modal instead of Rex. Should the selection snap to the first worktree row instead?

**Suggested fix:** none given.

### E7: Match the repo name in the Worktrees filter
- round: 1 (Q4)
- location: app/tui/src/filter.rs
- issue: none

Should the Worktrees filter also match the repo name (`org/repo`)? The main line shows it, but the spec lists only the number, title, author and branch.

**Suggested fix:** none given.
