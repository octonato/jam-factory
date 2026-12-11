# Verify: 1fe933d..1f9a8a1

- target: 1fe933d..1f9a8a1
- repo: /Users/renato/Sources/octonato/jam-factory/pane-layout
- branch: octonato/pane-layout
- head: 1f9a8a1
- pr: none
- run: factory:octonato/jam-factory/pane-layout/session-20261209-1857-3571819/round-1/

## Reviewers

- jam:independent-reviewer: 1,565 changed lines.
- superpowers:requesting-code-review: 1,565 changed lines.

## Findings

### F1: Each stats read writes new loose git objects
- severity: **should-fix**
- location: app/core/src/server/worktrees.rs:129
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

The stats route now computes `merged` with `holds_work`. For a worktree whose tip is not an ancestor of the target, `holds` falls through to `squashed`, which runs `git commit-tree` (worktrees.rs:463) in the main checkout. The commit carries the current time, so each read writes a new unreachable object, once for `HEAD` and once for `@{upstream}`. The TUI now reads this route every 30 s (app/tui/src/poll.rs:33).

**Evidence:** The independent reviewer's probe test made one unmerged worktree and called `stats_reply` three times, 1.1 s apart. Result: `loose objects grew from 5 to 8`. The other reviewer's script repeated the git calls of `squashed` and saw one new object per read. With an upstream, one unmerged worktree adds 2 objects per poll. That is about 240 an hour, or 5,760 a day. It passes `gc.auto` (6,700) in about a day, or in about 3 hours with 10 such worktrees. The user's own git commands then start auto-gc runs. Before this change, only the Desktop delete check reached `squashed`. Desktop reads stats only when its worktree list changes (app/core/dashboard/dashboard.html:3240).

**Suggested fix:** Stop writing a new object on each read. Make the squash commit deterministic, for example with `GIT_AUTHOR_DATE` and `GIT_COMMITTER_DATE` set to the tip's commit date. Or cache `merged` per tip sha and target sha in the server.

### F2: No test covers the `@{upstream}` target of `holds_work`
- severity: **should-fix**
- location: app/core/src/server/worktrees.rs:427
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

The four `stats_merged_*` tests build a main checkout with no upstream. No test checks the `@{upstream}` target. That target is how a PR merged on GitHub shows `merged` after a fetch and before a pull.

**Evidence:** Both reviewers changed the targets to `["HEAD"]`. All 31 `server::worktrees` tests still passed.

**Suggested fix:** Add two stats tests with an upstream, set up as in `removes_a_worktree_merged_into_the_upstream_only` (worktrees.rs:1484). Check that a fresh worktree stays unmerged when the upstream is ahead. Check that a branch squash-merged only into the upstream shows `merged: true`.

### F5: The Rex poll starts a missing Rex server
- severity: **should-fix**
- location: app/tui/src/rex.rs:115
- source: **superpowers:requesting-code-review**

`session_labels` runs `rex api call session.list` with the default flags. The poller runs it every 5 s (poll.rs:130). The `rex` CLI starts a missing local server by default. So opening the TUI with no Rex server starts one, and a server the user stops comes back within 5 s.

**Evidence:** `rex api call --help` prints `--autostart         start a missing local server (default true)`. `call` (rex.rs:207) passes only `api call {method} {args}`, with no `--autostart` flag.

**Suggested fix:** Pass `--autostart=false` in `session_labels` only. Keep the default for `t`, which should start a server. Put the flag after the first three args, so the poll test's `args[..3]` check still holds.

### F6: A fast-forward merged branch never shows `merged`
- severity: **nit**
- location: app/core/src/server/worktrees.rs:429 (429-431)
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

After a fast-forward merge, the tip sits on the target's first-parent history, so `holds_work` returns false. The first-parent rule cannot tell this branch from a fresh worktree. The TUI then shows no status, while the delete check `is_merged` (worktrees.rs:402) calls the same branch merged. GitHub merges always make new commits, so only local fast-forward merges and direct pushes hit this.

**Suggested fix:** Treat a branch as fresh only when its reflog holds just its creation entry. Or accept the limit and state it in the doc of `holds_work`.

### F8: The `RefreshPrs` doc comment is stale
- severity: **nit**
- location: app/tui/src/app.rs:47
- source: **superpowers:requesting-code-review**

The doc says "Lists the PRs of every repo now". The `r` key now also reads the worktree stats, because `run.rs` sends `force` and `read_stats` honours it. A reader of the doc misses the stats read.

**Suggested fix:** Say that the action lists the PRs and reads the worktree stats now.

### F9: The first board waits for every repo's stats
- severity: **nit**
- location: app/tui/src/poll.rs:123
- source: **superpowers:requesting-code-review**

The first `cycle` calls `read_stats` before it sends the first `Snapshot`. It reads each repo in turn, with a 120 s timeout per read (app/tui/src/client.rs:129). Each read now runs `git cherry` and `git rev-list --first-parent` per worktree. So the first board shows only after every stats read ends, which undoes part of the fast start from 1fe933d.

**Suggested fix:** Send a snapshot before the first stats read, or start the stats reads on the second cycle.

### F10: A re-created worktree shows the stats of the removed one
- severity: **nit**
- location: app/tui/src/poll.rs:162
- source: **superpowers:requesting-code-review**

`read_stats` extends the map and never removes an entry. The worktree list refreshes every 5 s, but the stats refresh every 30 s. A worktree re-created at a removed one's path shows the old title, diff and `merged` for up to 30 s. Desktop reads the stats again when the worktree list changes (dashboard.html:3240).

**Suggested fix:** Read the stats of a repo when its worktree paths change, and replace that repo's entries on each read.

## Dropped

- F3: `approved` follows GitHub's review decision, not "someone approved": fails rule 3. Desktop shows its `approved` label from the same `review` field (dashboard.html:3094). The server fills that field from `reviewDecision` (app/core/src/server/prs.rs:270). See Q2.
- F4: The Rex mark misses the review session after the PR closes (app/tui/src/board.rs:165): fails rule 3. The `t` key builds its label with the same author rule. Before this change, `t` also used my user for a row with no PR. After the merge, `t` on that row looks for `me@o/r/f` and creates a new session. The mark agrees with what `t` opens. See Q4.
- F7: `Action::Rex` carries the author twice (app.rs:42): fails rule 4. `author` repeats `row.author`, but nothing goes wrong.
- F11: Columns do not line up across the two panes (app/tui/src/ui.rs:104): fails rule 4. Each pane sizes its own columns. No failure is named, only a layout preference. See Q5.

## Open questions

- Q1 (F6): Fast-forward merges never show `merged`. In a probe, `/api/worktrees/merged` answered `true` after `git merge --ff-only fix`, but the stats entry said `merged: false`. Is that an accepted limit of the first-parent rule?
- Q2 (F3): Should `approved` mean GitHub's review decision is `APPROVED`, or that someone approved? In a repo that needs two approvals, one approval gives `REVIEW_REQUIRED`, so the row shows `to review` or `review requested`. The server already sends `reviewers`, but the TUI model drops them.
- Q3 (F5): `rex` runs every 5 s in the poll thread, and the TUI sets no timeout on it (poll.rs:130). If `rex api call session.list` blocks, the board stops refreshing and shows no error. Can it block when the Rex server is down or stuck? `rex api call --help` lists `--timeout` with a default of 10s per connection and nonstreaming request.
- Q4 (F4): After a reviewed PR merges, its row moves to My work and its label becomes `me@o/r/f`. Should the Rex mark, and `t`, still find the review session `alice@o/r/f`?
- Q5 (F11): Should both panes share one set of column widths, so their columns line up?
- Q6: The Rex mark now comes first, so the orange action mark is the second glyph. Should the action mark stay at the start of the line?
