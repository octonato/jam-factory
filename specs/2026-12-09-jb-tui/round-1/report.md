# Verify: 40ab1c2..ed603af

- target: 40ab1c2..ed603af
- repo: /Users/renato/Sources/octonato/jam-factory/jb-tui
- branch: octonato/jb-tui
- head: ed603af
- pr: none
- run: factory:octonato/jam-factory/jb-tui/session-20261209-1809-c083cf1/round-1/

## Reviewers

- jam:independent-reviewer: 4770 changed lines (both base reviewers run at 300 lines or more)
- superpowers:requesting-code-review: 4770 changed lines (both base reviewers run at 300 lines or more)

## Findings

### F1: An approval without a body never marks my own PR
- severity: **should-fix**
- location: app/core/src/server/watch.rs:933
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

The own watch reuses `comments()`, which skips every submitted review with an empty body (watch.rs:933 (933-939)). A plain "Approve" click has an empty body, so it adds no activity and sets no action mark. Commit 4655e85 says "Reviews and comments by other people mark them". The new entry at GLOSSARY.md:99 says the mark means "someone else reviewed or commented".

**Evidence:** Both reviewers ran a probe test. It polls own PR 12 with alice's earlier comment, scans, then polls again with `{"id":9,"state":"APPROVED","submitted_at":"2026-12-05T18:03:00Z","body":"","user":{"login":"alice"}}` on the reviews page. `own_notifications()` returns `[]` instead of the mark of PR 12. The `review_by` test helper always sends `"body": "Findings"`, so the existing tests miss this.

**Suggested fix:** For own watches (when `exclude` is set), count a submitted review even when its body is empty. Keep the body rule for review watches. Add a test with a body-less approval on an own PR.

### F2: A failing PR listing runs `gh pr list` every 5 seconds
- severity: **should-fix**
- location: app/tui/src/poll.rs:140
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

When `/api/prs/cached` returns `prs: null`, `prs()` calls the live `/api/prs` in the same cycle (poll.rs:140 (140-142)). `listed_at` does not limit this fallback. The server caches a listing only on success (app/core/src/server/prs.rs:495), so a repo whose listing keeps failing stays `null`. The server then runs `gh pr list` for that repo every 5 seconds for as long as the TUI runs. Triggers: gh is logged out, the machine is offline at start, GitHub rate-limits, or the repo has no GitHub remote. Commit 4655e85 says the TUI asks the server to list PRs with `gh` every 5 minutes.

**Evidence:** The independent reviewer's probe test sets `list_error` and runs cycles at +5 s, +10 s and +15 s. Each cycle made the calls `["repos", "cached /s/o/r/main", "list /s/o/r/main", "marks"]`. The other reviewer's probe gives the same result.

**Suggested fix:** Record a listing attempt per repo, whether it succeeds or not. Fall back to `/api/prs` on a `null` cache only when that repo has no attempt within the last `PRS_EVERY`. Add a test where the listing fails and later cycles read only the cache.

### F3: A key action's error disappears at the next snapshot
- severity: **should-fix**
- location: app/tui/src/run.rs:174
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

`apply()` always calls `app.set_error(snapshot.error)`. A good snapshot carries `None`, so it erases the error of a failed `z`, `i`, `t`, `j`, `Esc` or `g` (run.rs:136 (136-142)). The poll thread sends a snapshot every 5 seconds, whenever the key was pressed, so the error lasts 0 to 5 seconds. A user who presses `i` without IntelliJ may see only a flash and never learn why nothing opened. The spec, as both reviewers quote it, says a failed key action shows its error in the footer.

**Evidence:** The independent reviewer's probe calls `set_error(Some("Cannot run zed"))`, then `apply(Snapshot { board: Some(Board::default()), error: None })`. `app.error()` is `None` afterwards. The test `a_snapshot_without_a_board_keeps_the_board_loading` in run.rs covers only poll errors.

**Suggested fix:** Keep action errors apart from poll errors, for example in an `action_error` field that only a key clears. Show the action error first in the footer. Add a test where an action error survives a later good snapshot.

### F4: No test covers the branch filter of `own_notifications`
- severity: **nit**
- location: app/core/src/server/watch.rs:229
- source: **jam:independent-reviewer**

The independent reviewer removed `on_branch` from the filter, and all 46 watch tests still passed. A later change could drop the filter unnoticed. `/api/notifications` would then list own marks for worktrees that left the PR branch. The TUI matches marks by worktree and PR number, so users would rarely see it.

**Suggested fix:** Add a test that scans the worktree on another branch and expects no own mark.

### F6: A `null` reply from `session.list` breaks `t`
- severity: **nit**
- location: app/tui/src/rex.rs:54
- source: **superpowers:requesting-code-review**

`Sessions` declares `sessions: Vec<Session>`. `rex api describe session.list` types `sessions` as `null` or an array. By contrast, the `client.list` schema says its list is "never null". A `null` reply makes `t` fail with "Bad reply to rex api call session.list: invalid type: null" instead of creating the session. This can happen when the Rex server has no sessions.

**Suggested fix:** Declare `sessions: Option<Vec<Session>>` and treat `None` as an empty list. Add a test with `{"sessions":null}`.

### F7: No test covers the terminal restore on panic
- severity: **nit**
- location: app/tui/src/run.rs:65
- source: **jam:independent-reviewer**

The independent reviewer removed `let _ = leave();` from the panic hook, and all 57 TUI tests still passed. A later change could drop the restore unnoticed and leave the user's terminal in raw mode after a panic. The code is correct as written.

**Suggested fix:** Make the restore step of the hook injectable and test that a panic calls it. Or accept the gap, since a TTY test is hard.

### F8: Typo in the `Runner::run` doc
- severity: **nit**
- location: app/tui/src/runner.rs:21
- source: **jam:independent-reviewer**

The doc reads "Runs `program` with `args`, Returns its stdout." The comma should end the sentence, or "Returns" should be lowercase.

**Suggested fix:** Write "Runs `program` with `args` and returns its stdout."

## Dropped

- F5: Slow first draw and doubled `gh` traffic (poll.rs:79 and watch.rs:366): fails rule 4: the first cycle lists live on purpose, and the test `the_first_cycle_lists_prs_and_later_cycles_use_the_cache` pins it. The server's 5-minute listing feeds the new own watches. The `Esc` refresh waits behind a running listing because one thread runs all cycles. These are design choices that cost wait time and `gh` calls, not failures. See Q2 and Q3.
- F9: The `Watch` entry in the glossary still says "a PR being reviewed" (GLOSSARY.md:70): the code shows the change adds `Own-PR watch` as its own term at GLOSSARY.md:101. The `Watch` entry still describes review watches correctly, so the AGENTS.md rule to update a changed term does not apply.
- F10: README.md has no TUI usage section (README.md:250): fails rule 4: the footer lists every key (app/tui/src/ui.rs:29), and a config without `githubUser` stops the TUI with "~/.jam-factory/config.json has no githubUser" (app/tui/src/main.rs:45). The install text at README.md:132 already names `jam-board-tui`. No user lacks what they need to run it.

## Open questions

- Q1: app/tui/src/board.rs:58 and watch.rs:512 compare `pr.author == user` exactly, but GitHub logins ignore case. If the case of `githubUser` in the config differs from the login, all my PRs land in the Reviews pane and no own watch registers. Should the comparison ignore case?
- Q2 (F5): The first poll cycle lists every repo with `gh`, one after another, before it sends any board (poll.rs:79 (79-96)). Both panes show `Loading…` until all listings finish, even when the server already has a cache. Is that wait acceptable, or should the first board use the cache?
- Q3 (F5): With `githubUser` set, the server's watch thread now lists every configured repo every 5 minutes (watch.rs:366). The TUI also lists every repo every 5 minutes, so each repo gets two `gh pr list` calls per 5 minutes. Is that intended, or should the TUI rely on the server cache?
- Q4: `register` and `register_own` dedupe watches by repo and PR number only (watch.rs:533). If a review session exists on my own PR, the first watch to register wins. A review watch means my PR never gets an action mark. An own watch means the desktop loses that PR's review chip. Can a review session target my own PR?
- Q5 (F7): The panic hook restores the terminal for a panic on any thread. In a debug build, a panic on the poll thread or an action thread leaves the main loop drawing in a non-raw terminal with no new snapshots. The installed release build sets `panic = "abort"` (app/Cargo.toml:14), so there the process ends instead. The independent reviewer found no panic path today. Is the debug-build behaviour acceptable?
- Q6: The Reviews pane gets its marks from the existing review watches, which exist only for `flow: review` sessions. A PR checked out in a worktree without a review session never gets a mark. Comment marks on a review watch also need a submitted review or a dismissal first. Is this intended?
- Q7: The Rex label `{author}@{org}/{repo}/{last segment}` (app/tui/src/rex.rs:103) gives `me@o/r/fix` for both `x/fix` and `y/fix`. `t` on the second worktree then jumps to the first one's session. The spec sets this label. Should the label keep the whole branch?
- Q8 (F3): When a poll error and an action error both exist, which one should the footer show? Should anything other than a key clear the action error, such as a timeout?
