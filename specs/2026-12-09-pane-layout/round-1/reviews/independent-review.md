NEEDS WORK

## Findings

1. **should-fix**: `app/core/src/server/worktrees.rs:129`. The read-only stats route now writes a new git commit object for each unmerged worktree on every read. The TUI polls this route every 30 s.
   - `stats` calls `holds_work`. For a branch that is not an ancestor of the target, `holds` falls through to `squashed`, which runs `git commit-tree` (`worktrees.rs:463`) in the main checkout. The commit carries the current time, so each read makes a new unreachable object. It runs once per target (`HEAD` and `@{upstream}`).
   - Before this change, only a user-started removal reached that path. Now the poll does (`app/tui/src/poll.rs:33`). Each read also runs `git cherry`, which computes patch IDs for every target commit since the fork point.
   - The cost: one unmerged worktree with an upstream adds about 5,760 loose objects a day while the TUI is open. That passes `gc.auto` (6,700) about once a day, so the user's own git commands start auto-gc runs.
   - Evidence: I added a probe test in a throwaway worktree. It made one unmerged worktree, then called `stats_reply` three times, 1.1 s apart. Result: `loose objects grew from 5 to 8`.

2. **should-fix**: `app/tui/src/board.rs:165` (165-169). The Rex mark misses the existing session of a review worktree once its PR is merged or closed. That row is exactly the cleanup case that shows `merged`.
   - With an open PR, `t` creates the session `alice@o/r/f`. After the merge there is no open PR, so the row moves to My work. Its author becomes my user, so the mark looks for `me@o/r/f`.
   - The requirement says the indicator shows when a Rex session exists for the row's worktree.
   - Evidence: I added a probe test to `board::tests` with the Rex label `alice@o/r/f`. With the open PR, `rex` is true. Without the PR, `after.mine[0].rex` is false. The test failed with `after the PR merged: label me@o/r/f`.

3. **should-fix**: `worktrees.rs:427`. No stats test covers the `@{upstream}` target of `holds_work`. That target is how a PR merged on GitHub shows `merged` after a fetch but before a pull.
   - Evidence: I changed the mutation to `["HEAD"].iter().any(...)`. All 31 `server::worktrees` tests still passed. All four `stats_merged_*` tests use a main checkout without an upstream.

## Questions

- **Fast-forward merges never show `merged`.** The first-parent rule cannot tell a fast-forward merged branch from a fresh worktree, because both tips sit on the target's first-parent history. In a probe test I ran `git merge --ff-only fix`. `/api/worktrees/merged` answered `true`, but the stats entry said `merged: false`. The TUI and the delete check then disagree for that branch. Is that an accepted limit of the design?
- **`approved` uses GitHub's review decision, not "someone approved".** `board.rs:67` tests `pr.review == Review::Approved`, and `review` is `reviewDecision` when GitHub gives one. Take a repo that needs two approvals: one approval gives `REVIEW_REQUIRED`, so the row shows `to review` or `review requested`. The server already sends `reviewers`, but the TUI model drops them. Which meaning is intended?
- **`rex` runs every 5 s in the poll thread, with no timeout.** `poll.rs:130` calls `SystemRunner`, which waits on `Command::output()` with no bound. The HTTP calls of the same loop have 5 s and 120 s timeouts. If `rex api call session.list` ever blocks, the board stops refreshing, and no error shows. Can that CLI block when the Rex server is down or stuck?

## Verification

- Target: `1fe933d..1f9a8a1` on `octonato/pane-layout`. I reviewed commit `1f9a8a18cb5da8981d5386154b0413df676c0fb8`.
- I ran everything in a throwaway worktree at that commit, created with `git worktree add --detach`, then removed it. The checkout was not touched.
- `cargo +1.95.0 test --locked -p jam-board-tui -p jam-board-core`: all passed. That is 76 + 2 TUI tests and 354 + 50 + 12 core tests. With `--nocapture`, the four `stats_merged_*` tests run for real and are not skipped for a missing git.
- `cargo fmt --all -- --check`: clean. `cargo clippy --locked -p jam-board-tui -p jam-board-core --all-targets -- -D warnings`: clean.
- Mutation: always passing the first-parent check failed `stats_merged_is_false_for_a_fresh_worktree` and `stats_give_the_first_commit_...`, so the fresh-worktree rule is covered.
- Mutation: dropping `@{upstream}` survived (finding 3).
- Probes: the loose-object growth (finding 1), the Rex mark (finding 2) and the fast-forward case (Questions), as described above.
- I did not run the dashboard `node --test` suite or the Tauri build. This change does not touch them.
- Scope: every changed file belongs to the task. `GLOSSARY.md` adds **Rex mark** and **PR status**, as `AGENTS.md` asks.
