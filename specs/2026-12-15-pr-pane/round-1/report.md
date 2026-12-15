# Verify: 8c98aba..HEAD

- target: 8c98aba..HEAD
- repo: /Users/renato/Sources/octonato/jam-factory/pr-pane
- branch: octonato/pr-pane
- head: 8371aff
- pr: none
- run: factory:octonato/jam-factory/pr-pane/session-20261215-1810-40e3ad0/round-1/

## Reviewers

- jam:independent-reviewer: 2763 changed lines
- jam:requirements-reviewer: 2763 changed lines

## Findings

### F1: `MIN_GAP` stretches each repo's poll interval past `prPollMinutes` when there are many repos
- severity: **should-fix**
- location: app/core/src/server/pr_poll.rs:34
- source: **jam:requirements-reviewer, jam:independent-reviewer**

The `jam-board-prs` thread waits 60 s after each poll and wakes every 15 s. So it polls at most one repo every 60 to 75 s, across all repos. With more than about 4 repos at the 5-minute default, no repo gets polled at its configured interval. README.md:204 says `prPollMinutes` is "the minutes between two background PR polls of the repo". Without `githubUser`, this thread is the only background check. F2 hides the problem today when `githubUser` is set.

**Evidence:** The requirements reviewer simulated `Schedule` with 10 repos at 5 minutes, a wake every 15 s and 3 s per poll, over 60 minutes. Each repo was polled 5 or 6 times: `{r0: 6, r1: 6, r2: 5, r3: 5, r4: 6, r5: 6, r6: 6, r7: 6, r8: 5, r9: 6}`. That is one poll every 10 to 12 minutes, not every 5. The arithmetic agrees: 300 s / 75 s gives about 4 repos before intervals stretch.

**Suggested fix:** Use a short gap, such as 5 to 10 s, or derive it from the shortest interval divided by the repo count. The jittered due times already keep repos apart. If the cap is intended, state in README.md:204 that many repos stretch the interval (see Q1).

### F2: Every PR listing records new PRs, so `prPollMinutes` does not control new-PR checks
- severity: **should-fix**
- location: app/core/src/server/prs.rs:555
- source: **jam:independent-reviewer, jam:requirements-reviewer**

`list_prs` now records news and stamps the listing time for every caller (prs.rs:555 (555-556)). The watch thread calls it for every configured repo when `githubUser` is set: at startup and then every 5 minutes (app/core/src/server/watch.rs:367, called from watch.rs:750 and watch.rs:764). The `GET /api/repos/github` route calls it too (app/core/src/server/repo_github.rs:194). As a result:

- A repo with `prPollMinutes: 0` or a negative value still gets new PR marks within 5 minutes, and `gh pr list` still runs for it. README.md:204 says zero "turns polling off".
- A repo with `prPollMinutes: 30` is still checked every 5 minutes.
- The watch thread checks every repo back to back, with no spread.
- The poller counts each of these listings as a poll (pr_poll.rs:72), so its jittered due times keep moving behind the watch thread's fixed checks.

**Evidence:** Both reviewers wrote a probe test at 8371aff. It uses a `RepoList` with GitHub user `me` and `poll_intervals` returning `{/m: None}`. A gh stub returns `[#1]`, then `[#1, #2]`. Two calls to `Watches::poll_github` leave `cache.new_prs()` = `[NewPrs { repo: "/m", numbers: [2] }]`. So a repo with polling off got a mark.

**Suggested fix:** Move the `record` call and the `times` stamp out of `list_prs`. Call them only from the listings that count as checks, such as `pr_poll::wake` and the `GET /api/prs` route (TUI Enter and ⌘r). The watch thread and `GET /api/repos/github` then refresh the cache without touching `seen`. The next real check still finds the PR unseen and marks it (see Q2).

### F3: `pr-news.json` is not documented
- severity: **nit**
- location: README.md:204
- source: **jam:requirements-reviewer**

The server keeps the seen and new PRs in `~/.jam-factory/pr-news.json` (repos.rs:153). The README never names this file. It does name `watches.json`, a file of the same kind (README.md:273). A user who wants to find or reset the new PR marks has nothing to go on.

**Suggested fix:** Add one sentence near README.md:204, in the style of README.md:273: "`jam-factory-server` keeps the seen and new PRs in `~/.jam-factory/pr-news.json`."

### F4: Old PRs get marked new in repos with more than 100 open PRs
- severity: **nit**
- location: app/core/src/server/pr_news.rs:67
- source: **jam:independent-reviewer, jam:requirements-reviewer**

`list_prs` asks gh for at most 100 open PRs (prs.rs:544), so gh leaves out the oldest ones. When a listed PR closes, the 101st PR enters the listing. `record` (pr_news.rs:67 (67-91)) has never seen it, so it marks this old PR as new.

**Suggested fix:** When a listing returns the limit, mark only numbers above the highest seen number. Mark the rest as seen.

### F5: Two overlapping listings of one repo can lose a new mark for good
- severity: **nit**
- location: app/core/src/server/pr_news.rs:89
- source: **jam:independent-reviewer, jam:requirements-reviewer**

`list_prs` runs gh without a lock and records the result when gh returns. So `record` sees listings in the order they finish, not the order they started. Suppose a background listing starts before PR 3 opens, and a TUI Enter listing starts after. The TUI listing finishes first, marks 3 as new and adds it to `seen`. Then the older listing records: `new.retain` drops 3, and `seen` keeps it, so no later listing marks 3 again. The window is short, but the watch thread, `jam-board-prs` and the TUI now all list the same repos.

**Suggested fix:** Hold a per-repo lock across the gh call and the record. Or skip a record whose listing started before the last recorded listing of that repo.

### F6: No test checks that `list_prs` passes the GitHub user to `record`
- severity: **nit**
- location: app/core/src/server/prs.rs:555
- source: **jam:independent-reviewer**

The rule "my own PRs are never new" depends on `list_prs` passing `user` to `record`. No test lists a PR by the user through `list_prs`. Changing `record(&main.path, &prs, user)` to `record(&main.path, &prs, None)` passes `cargo test -p jam-board-core --all-targets` (366 + 53 + 12 tests). Only the `PrNews` unit test `my_own_new_pr_is_not_new` (pr_news.rs:251) covers the rule.

**Suggested fix:** Add a PR by `me` to the second listing of `list_prs_records_new_prs_and_the_listing_time` (prs.rs:1490). Assert that it is not new.

## Dropped

## Open questions

- Q1 (F1): Is `MIN_GAP` meant to cap the total poll rate above `prPollMinutes`? If so, README.md:204 should say that many repos stretch the interval.
- Q2 (F2): Should a TUI listing (Enter or ⌘r) mark new PRs in a repo whose `prPollMinutes` is zero or negative? Should a `GET /api/repos/github` refresh mark them?
- Q3: The Repos pane PR count includes PRs a worktree holds, but the PRs pane hides them (app/tui/src/app.rs:859). A repo can show "5" next to 3 rows. Is that intended?
- Q4: The Repos pane ▲ stays when a worktree holds every new PR, for example after checking out a new PR with `c`. It stays until Esc. Is that intended?
- Q5: The PRs pane filter stays on when the Repos selection moves to another repo. The old modal opened each repo with no filter. Is that intended?
- Q6: After a failed listing, the PRs pane shows "Loading…" with no end (app/tui/src/ui.rs:435). The old modal did the same. Should the pane show the error instead?
- Q7: The `ListPrs` error starts with the main checkout path, not the repo name (app/tui/src/actions.rs:153). `refresh.rs` does the same. Should it name the repo?
- Q8: `o` now always opens the PR on GitHub, because the PRs pane hides PRs a worktree holds. It no longer opens a held checkout. Is that intended?
