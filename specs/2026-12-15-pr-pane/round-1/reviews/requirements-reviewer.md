**Verdict: NEEDS WORK**

The TUI part meets the requirements. The new-PR polling does not. The existing watch thread now also checks every repo for new PRs every 5 minutes. That breaks `prPollMinutes` and the requirement to spread polls out.

## Findings

**1. should-fix: every PR listing counts as a new-PR check, including the watch thread's**
- **Where:** `app/core/src/server/prs.rs:555` (555-556).
- **Cause:** `list_prs` now records news and the listing time for every caller. One caller is the watch thread, which predates this change. When `githubUser` is set, `Watches::poll_github` lists every configured repo, one after another. It does this at startup and then every 5 minutes (`app/core/src/server/watch.rs:367`, called from watch.rs:764).
- **What goes wrong:**
  - A repo with `prPollMinutes: 0` or a negative value still gets new PR marks within 5 minutes. The requirement says no polling for that repo.
  - A repo with `prPollMinutes: 30` is still checked every 5 minutes.
  - All repos are checked at the same moment every 5 minutes, with no drift. The requirement forbids this.
  - The poller treats each of these listings as its own poll (`app/core/src/server/pr_poll.rs:72`). Its jittered due times keep moving behind the watch thread's fixed checks.
- **Evidence:** I wrote a probe test at 8371aff:
  - `RepoList` with `github_user = "me"` and `poll_intervals = {path: None}`.
  - A gh stub returns `[#1]`, then `[#1, #2]`.
  - Two calls to `Watches::poll_github` give `cache.new_prs()` = `[("/nonexistent/o/r/main", [2])]`, so a repo with polling off got a mark.
- **Fix:** Move `record` and the `times` stamp out of `list_prs`. Call them only where a listing should count as a check: `pr_poll::wake` and the `GET /api/prs` route (TUI Enter and ⌘r). The watch thread would then refresh the cache without touching `seen`. The next real check still finds the PR unseen and marks it.

**2. should-fix: `MIN_GAP` stretches the interval when there are many repos**
- **Where:** pr_poll.rs:34.
- **Cause:** The 60 s gap between any two polls allows at most one repo per minute across all repos.
- **What goes wrong:** With more repos than interval minutes, no repo is polled at its configured interval. Finding 1 hides this today. It shows once finding 1 is fixed.
- **Evidence:** I simulated `Schedule` with 10 repos at 5 minutes, a wake every 15 s, 3 s per poll, over 60 minutes. Each repo was polled 5 or 6 times (`{r0: 6, r1: 6, r2: 5, r3: 5, r4: 6, r5: 6, r6: 6, r7: 6, r8: 5, r9: 6}`). That is every 10 to 12 minutes, not every 5.
- **Fix:** Use a short gap such as 5 to 10 s, or derive it from the shortest interval divided by the repo count. The gap already keeps repos apart. 60 s is not needed for that.

**3. nit: old PRs get marked new in repos with more than 100 open PRs**
- **Where:** `app/core/src/server/pr_news.rs:67` (67-90), together with `--limit 100` at prs.rs:545.
- **What goes wrong:** gh lists only the 100 newest open PRs. When one of them merges, the 101st (an old PR) enters the list. It is unseen, so it gets marked new.
- **Fix:** When a listing hits the limit, mark only numbers above the highest seen number.

**4. nit: two overlapping listings of the same repo can lose a mark**
- **Where:** prs.rs:555.
- **Cause:** Two listings of one repo can overlap, for example the poller and the watch thread, or a TUI Enter. They are recorded in the order they finish, not the order they started.
- **What goes wrong:** Suppose the listing that started first finishes last and lacks a PR the other listing just marked. `new.retain` (pr_news.rs:89) drops the mark, but `seen` keeps the number. That PR is never marked. The window is narrow.
- **Fix:** Keep a per-repo lock across the gh call, or ignore a listing that started before the last recorded one.

**5. nit: `pr-news.json` is not documented**
- **Where:** `README.md`.
- **What goes wrong:** `~/.jam-factory/pr-news.json` appears nowhere in the README. The similar `watches.json` is documented (README.md:273). A user who wants to find or reset the new PR marks has nothing to go on.

## Questions
- The PR count in the Repos pane includes PRs a worktree holds, but the PRs pane hides them. A repo can show "5" next to 3 rows. Is that intended?
- The PRs pane filter stays on when the Repos selection moves to another repo. The old modal opened each repo with no filter. Is that intended?

## Set aside
- **Terminal tests:** 5 `server::terminal` tests failed once (WebSocket reset). `terminal.rs` is outside the diff, and a rerun of the same package set passed all 43, so this is an environment flake.
- **"Loading…" after a failed listing:** the pane shows it with no end, as the old modal did.
- **Error prefix:** the `ListPrs` error starts with the main path, not the repo name. `refresh.rs` does the same.
- **Shutdown delay:** the poller sleeps 15 s without checking `stop`. The watch thread does the same.
- **`o` key:** it now always opens GitHub. This follows from hiding PRs a worktree holds, which is required.
- **Size of `seen`:** it grows without bound, but a few bytes per PR causes no failure.
- **Mark with every new PR hidden:** the Repos-pane mark stays when a worktree holds every new PR. Esc dismisses it, as required.

## Verification
- **Commit reviewed:** 8371aff (range 8c98aba..HEAD).
- **Tests:** `cargo +1.95.0 test --locked` on jam-board-core, jam-board, jam-factory-store and jam-factory-server. All pass: core lib 366, core `tests/server.rs` 53, `version_script` 12, tui 284 + 2 + 16, store 218, server `startup` 7. The first run had the 5 terminal flakes above. A rerun passed.
- **Lint:** `cargo fmt --all -- --check` is clean. `cargo clippy --all-targets -- -D warnings` on those crates is clean.
- **Probes:** I ran two probe tests in a detached worktree at 8371aff. Both failed as described in findings 1 and 2. I then removed the worktree.
- **Not run:** the Node dashboard tests and src-tauri. Neither is in the diff.
- **Working tree:** still clean. The only change is build output in `app/target`.
