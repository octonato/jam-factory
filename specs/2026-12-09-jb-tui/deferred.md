# Deferred: session-20261209-1809-c083cf1

### E1: No test covers the branch filter of `own_notifications`
- round: 1 (F4)
- location: app/core/src/server/watch.rs:229
- issue: none

The independent reviewer removed `on_branch` from the filter, and all 46 watch tests still passed. A later change could drop the filter unnoticed. `/api/notifications` would then list own marks for worktrees that left the PR branch. The TUI matches marks by worktree and PR number, so users would rarely see it.

**Suggested fix:** Add a test that scans the worktree on another branch and expects no own mark.

### E2: A `null` reply from `session.list` breaks `t`
- round: 1 (F6)
- location: app/tui/src/rex.rs:54
- issue: none

`Sessions` declares `sessions: Vec<Session>`. `rex api describe session.list` types `sessions` as `null` or an array. A `null` reply makes `t` fail with "Bad reply to rex api call session.list: invalid type: null" instead of creating the session. This can happen when the Rex server has no sessions.

**Suggested fix:** Declare `sessions: Option<Vec<Session>>` and treat `None` as an empty list. Add a test with `{"sessions":null}`.

### E3: No test covers the terminal restore on panic
- round: 1 (F7)
- location: app/tui/src/run.rs:65
- issue: none

The independent reviewer removed `let _ = leave();` from the panic hook, and all 57 TUI tests still passed. A later change could drop the restore unnoticed and leave the user's terminal in raw mode after a panic. The code is correct as written.

**Suggested fix:** Make the restore step of the hook injectable and test that a panic calls it. Or accept the gap, since a TTY test is hard.

### E4: Typo in the `Runner::run` doc
- round: 1 (F8)
- location: app/tui/src/runner.rs:21
- issue: none

The doc reads "Runs `program` with `args`, Returns its stdout." The comma should end the sentence, or "Returns" should be lowercase.

**Suggested fix:** Write "Runs `program` with `args` and returns its stdout."

### E5: GitHub login case in the author comparison
- round: 1 (Q1)
- location: app/tui/src/board.rs:58
- issue: none

app/tui/src/board.rs:58 and watch.rs:512 compare `pr.author == user` exactly, but GitHub logins ignore case. If the case of `githubUser` in the config differs from the login, all my PRs land in the Reviews pane and no own watch registers. Should the comparison ignore case?

**Suggested fix:** Decide whether the comparison should ignore case.

### E6: The first board waits for live PR listings
- round: 1 (Q2)
- location: app/tui/src/poll.rs:79
- issue: none

The first poll cycle lists every repo with `gh`, one after another, before it sends any board (poll.rs:79 (79-96)). Both panes show `Loading…` until all listings finish, even when the server already has a cache. Is that wait acceptable, or should the first board use the cache?

**Suggested fix:** Decide whether the first board should use the server cache.

### E7: Two `gh pr list` calls per repo every 5 minutes
- round: 1 (Q3)
- location: app/core/src/server/watch.rs:366
- issue: none

With `githubUser` set, the server's watch thread now lists every configured repo every 5 minutes (watch.rs:366). The TUI also lists every repo every 5 minutes, so each repo gets two `gh pr list` calls per 5 minutes. Is that intended, or should the TUI rely on the server cache?

**Suggested fix:** Decide whether the TUI should rely on the server cache.

### E8: A review session on my own PR
- round: 1 (Q4)
- location: app/core/src/server/watch.rs:533
- issue: none

`register` and `register_own` dedupe watches by repo and PR number only (watch.rs:533). If a review session exists on my own PR, the first watch to register wins. A review watch means my PR never gets an action mark. An own watch means the desktop loses that PR's review chip. Can a review session target my own PR?

**Suggested fix:** Decide whether a review session can target my own PR.

### E9: A thread panic in a debug build
- round: 1 (Q5)
- location: app/tui/src/run.rs:65
- issue: none

The panic hook restores the terminal for a panic on any thread. In a debug build, a panic on the poll thread or an action thread leaves the main loop drawing in a non-raw terminal with no new snapshots. The installed release build sets `panic = "abort"` (app/Cargo.toml:14), so there the process ends instead. Is the debug-build behaviour acceptable?

**Suggested fix:** Decide whether the debug-build behaviour is acceptable.

### E10: Review marks need a review session
- round: 1 (Q6)
- location: app/core/src/server/watch.rs
- issue: none

The Reviews pane gets its marks from the existing review watches, which exist only for `flow: review` sessions. A PR checked out in a worktree without a review session never gets a mark. Comment marks on a review watch also need a submitted review or a dismissal first. Is this intended?

**Suggested fix:** Decide whether worktrees without a review session should get review marks.

### E11: Rex labels can collide
- round: 1 (Q7)
- location: app/tui/src/rex.rs:103
- issue: none

The Rex label `{author}@{org}/{repo}/{last segment}` gives `me@o/r/fix` for both `x/fix` and `y/fix`. `t` on the second worktree then jumps to the first one's session. The spec sets this label. Should the label keep the whole branch?

**Suggested fix:** Decide whether the label should keep the whole branch.

### E12: Which error the footer shows
- round: 1 (Q8)
- location: app/tui/src/run.rs:174
- issue: none

When a poll error and an action error both exist, which one should the footer show? Should anything other than a key clear the action error, such as a timeout?

**Suggested fix:** Decide the footer's error order and lifetime. T10 shows the action error first and clears it on a key press.
