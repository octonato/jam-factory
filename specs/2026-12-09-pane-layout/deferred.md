# Deferred: session-20261209-1857-3571819

### E1: A fast-forward merged branch never shows `merged`
- round: 1 (F6)
- location: app/core/src/server/worktrees.rs:429 (429-431)
- issue: none

After a fast-forward merge, the tip sits on the target's first-parent history, so `holds_work` returns false. The first-parent rule cannot tell this branch from a fresh worktree. The TUI then shows no status, while the delete check `is_merged` (worktrees.rs:402) calls the same branch merged. GitHub merges always make new commits, so only local fast-forward merges and direct pushes hit this.

**Suggested fix:** Treat a branch as fresh only when its reflog holds just its creation entry. Or accept the limit and state it in the doc of `holds_work`.

### E2: The `RefreshPrs` doc comment is stale
- round: 1 (F8)
- location: app/tui/src/app.rs:47
- issue: none

The doc says "Lists the PRs of every repo now". The `r` key now also reads the worktree stats, because `run.rs` sends `force` and `read_stats` honours it. A reader of the doc misses the stats read.

**Suggested fix:** Say that the action lists the PRs and reads the worktree stats now.

### E3: The first board waits for every repo's stats
- round: 1 (F9)
- location: app/tui/src/poll.rs:123
- issue: none

The first `cycle` calls `read_stats` before it sends the first `Snapshot`. It reads each repo in turn, with a 120 s timeout per read (app/tui/src/client.rs:129). Each read now runs `git cherry` and `git rev-list --first-parent` per worktree. So the first board shows only after every stats read ends, which undoes part of the fast start from 1fe933d.

**Suggested fix:** Send a snapshot before the first stats read, or start the stats reads on the second cycle.

### E4: A re-created worktree shows the stats of the removed one
- round: 1 (F10)
- location: app/tui/src/poll.rs:162
- issue: none

`read_stats` extends the map and never removes an entry. The worktree list refreshes every 5 s, but the stats refresh every 30 s. A worktree re-created at a removed one's path shows the old title, diff and `merged` for up to 30 s. Desktop reads the stats again when the worktree list changes (dashboard.html:3240).

**Suggested fix:** Read the stats of a repo when its worktree paths change, and replace that repo's entries on each read.

### E5: Is the fast-forward limit of `merged` accepted?
- round: 1 (Q1)
- location: app/core/src/server/worktrees.rs:429
- issue: none

Fast-forward merges never show `merged`. In a probe, `/api/worktrees/merged` answered `true` after `git merge --ff-only fix`, but the stats entry said `merged: false`. Is that an accepted limit of the first-parent rule?

**Suggested fix:** none given.

### E6: What should `approved` mean?
- round: 1 (Q2)
- location: app/tui/src/board.rs:67
- issue: none

Should `approved` mean GitHub's review decision is `APPROVED`, or that someone approved? In a repo that needs two approvals, one approval gives `REVIEW_REQUIRED`, so the row shows `to review` or `review requested`. The server already sends `reviewers`, but the TUI model drops them.

**Suggested fix:** none given.

### E7: Can the Rex poll block the board?
- round: 1 (Q3)
- location: app/tui/src/poll.rs:130
- issue: none

`rex` runs every 5 s in the poll thread, and the TUI sets no timeout on it. If `rex api call session.list` blocks, the board stops refreshing and shows no error. Can it block when the Rex server is down or stuck? `rex api call --help` lists `--timeout` with a default of 10s per connection and nonstreaming request.

**Suggested fix:** none given.

### E8: Should the Rex mark find the review session after the PR merges?
- round: 1 (Q4)
- location: app/tui/src/board.rs:165
- issue: none

After a reviewed PR merges, its row moves to My work and its label becomes `me@o/r/f`. Should the Rex mark, and `t`, still find the review session `alice@o/r/f`?

**Suggested fix:** none given.

### E9: Should both panes share one set of column widths?
- round: 1 (Q5)
- location: app/tui/src/ui.rs:104
- issue: none

Each pane sizes its own columns, so the columns of My work and Reviews do not line up.

**Suggested fix:** none given.

### E10: Should the action mark stay at the start of the line?
- round: 1 (Q6)
- location: app/tui/src/ui.rs
- issue: none

The Rex mark now comes first, so the orange action mark is the second glyph. The request asked for the Rex mark before the dot.

**Suggested fix:** none given.
