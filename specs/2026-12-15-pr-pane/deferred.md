# Deferred: session-20261215-1810-40e3ad0

### E1: `pr-news.json` is not documented
- round: 1 (F3)
- location: README.md:204
- issue: none

The server keeps the seen and new PRs in `~/.jam-factory/pr-news.json` (repos.rs:153). The README never names this file. It does name `watches.json`, a file of the same kind (README.md:273). A user who wants to find or reset the new PR marks has nothing to go on.

**Suggested fix:** Add one sentence near README.md:204, in the style of README.md:273: "`jam-factory-server` keeps the seen and new PRs in `~/.jam-factory/pr-news.json`."

### E2: Old PRs get marked new in repos with more than 100 open PRs
- round: 1 (F4)
- location: app/core/src/server/pr_news.rs:67
- issue: none

`list_prs` asks gh for at most 100 open PRs (prs.rs:544), so gh leaves out the oldest ones. When a listed PR closes, the 101st PR enters the listing. `record` (pr_news.rs:67 (67-91)) has never seen it, so it marks this old PR as new.

**Suggested fix:** When a listing returns the limit, mark only numbers above the highest seen number. Mark the rest as seen.

### E3: Two overlapping listings of one repo can lose a new mark for good
- round: 1 (F5)
- location: app/core/src/server/pr_news.rs:89
- issue: none

`list_prs` runs gh without a lock and records the result when gh returns. So `record` sees listings in the order they finish, not the order they started. Suppose a background listing starts before PR 3 opens, and a TUI Enter listing starts after. The TUI listing finishes first, marks 3 as new and adds it to `seen`. Then the older listing records: `new.retain` drops 3, and `seen` keeps it, so no later listing marks 3 again.

**Suggested fix:** Hold a per-repo lock across the gh call and the record. Or skip a record whose listing started before the last recorded listing of that repo.

### E4: No test checks that `list_prs` passes the GitHub user to `record`
- round: 1 (F6)
- location: app/core/src/server/prs.rs:555
- issue: none

The rule "my own PRs are never new" depends on `list_prs` passing `user` to `record`. Changing `record(&main.path, &prs, user)` to `record(&main.path, &prs, None)` passes every test. Only the `PrNews` unit test `my_own_new_pr_is_not_new` (pr_news.rs:251) covers the rule.

**Suggested fix:** Add a PR by `me` to the second listing of `list_prs_records_new_prs_and_the_listing_time` (prs.rs:1490). Assert that it is not new.

### E5: Is `MIN_GAP` meant to cap the total poll rate above `prPollMinutes`?
- round: 1 (Q1)
- location: app/core/src/server/pr_poll.rs:34
- issue: none

Open question. If the cap is intended, README.md:204 should say that many repos stretch the interval.

**Suggested fix:** Answered by the fix task for F1.

### E6: Should TUI listings and `GET /api/repos/github` mark new PRs in a repo whose polling is off?
- round: 1 (Q2)
- location: app/core/src/server/prs.rs:555
- issue: none

Open question. A TUI listing (Enter or ⌘r) and a `GET /api/repos/github` refresh both list PRs.

**Suggested fix:** The fix task for F2 records only the poller and `GET /api/prs`, as spec item 19 says.

### E7: The Repos pane PR count includes PRs a worktree holds
- round: 1 (Q3)
- location: app/tui/src/app.rs:859
- issue: none

Open question. The PRs pane hides PRs a worktree holds, so a repo can show "5" next to 3 rows.

**Suggested fix:** none given.

### E8: The Repos pane ▲ stays when a worktree holds every new PR
- round: 1 (Q4)
- location: app/tui/src/ui.rs
- issue: none

Open question. After checking out a new PR with `c`, the mark stays until Esc.

**Suggested fix:** none given.

### E9: The PRs pane filter stays on when the Repos selection moves
- round: 1 (Q5)
- location: app/tui/src/app.rs
- issue: none

Open question. The old modal opened each repo with no filter.

**Suggested fix:** none given.

### E10: A failed listing leaves the PRs pane on "Loading…"
- round: 1 (Q6)
- location: app/tui/src/ui.rs:435
- issue: none

Open question. The old modal did the same. The pane could show the error instead.

**Suggested fix:** none given.

### E11: The `ListPrs` error starts with the main checkout path
- round: 1 (Q7)
- location: app/tui/src/actions.rs:153
- issue: none

Open question. `refresh.rs` does the same. The error could name the repo.

**Suggested fix:** none given.

### E12: `o` always opens the PR on GitHub
- round: 1 (Q8)
- location: app/tui/src/app.rs
- issue: none

Open question. The PRs pane hides PRs a worktree holds, so `o` no longer opens a held checkout.

**Suggested fix:** none given.
