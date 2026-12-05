NEEDS WORK

## Findings

1. **should-fix**: `app/core/dashboard/dashboard.html:5338` (`runAction`), `dashboard.html:5346` (`goToWorktree`), `dashboard.html:1288` (`CARD_ACTIONS`). Removing the Sessions page leaves unreachable code, and the task asks for none.
   - Only `onCardAction` calls `runAction` (`dashboard.html:2140`). It listens on `#session-card`, and that strip renders only `STRIP_ACTIONS`, the archive button (`dashboard.html:4138`).
   - So the `worktree`, `lazygit` and tool branches of `runAction` never run, and nothing else calls `goToWorktree`. Five of the six `CARD_ACTIONS` entries are never rendered. Their key hints (c, i, e, t, g) name Sessions-list keys that no longer exist.
   - Evidence (mutation): in a throwaway worktree, I cut `runAction` down to the archive branch, deleted `goToWorktree` and left only the archive entry in `CARD_ACTIONS`. `node --test core/dashboard/dashboard.test.cjs` still passes 451 of 451.

2. **should-fix**: `dashboard.html:2608` (`onDashboardClick`), `dashboard.html:157` (`.repo-tile`). An error tile still responds to a click, but the task says it offers no actions.
   - `onDashboardClick` never checks `repo.error`. The error tile keeps the pointer cursor and the hover border.
   - A click opens the PRs page of the broken checkout, and ⌘-click opens that page in a window. The page runs `gh pr list` in the broken folder. It also shows a `+` button that does nothing, because `createWorktree` returns early for a repo with an error (`dashboard.html:5398`).
   - The test `an error tile has no buttons` only checks for buttons.
   - Evidence (scenario): after `tilesApp()` and `clickTile(app, brokenPath)`, `location.hash` is `#/prs/%2Fs%2Fx%2Fbroken` instead of `#/`.

3. **nit**: `dashboard.html:1940` (`refreshRepoGithub`). The page replaces its values with the server reply. So it keeps the last good values only while the server still caches them.
   - After a `jam-factory-server` restart, an open dashboard whose next refresh fails loses the name, version and PR count.
   - Scenario: the cached sdk tile shows. Then the refresh returns `{name: null, version: null, prs: null, error: 'gh: offline'}`, the reply of a restarted server whose `gh` calls fail. The tile then reads `sdk akka/sdk – PRs … gh: offline` instead of `akka-javasdk akka/sdk v3.4.1 3 PRs … gh: offline`.

4. **nit**: `README.md:217`. The new paragraph on the home page leaves out the automatic refresh: every 5 minutes, one repo at a time, while the page shows. A reader learns only about the refresh button.

## Questions

- Each page runs its own scheduler. A page reads the cached route only when it builds the dashboard. So the app window and a browser tab on `#/` each refresh every repo every 5 minutes, at nearly the same time. Does "at most one at a time" mean per page or per server?
- Nothing times out a refresh. A hung `gh` call keeps `refreshing: true`. Then `nextDueRepo` (`dashboard.html:1947`) returns null for every repo until the page reloads. The PRs route has no timeout either, so this follows the sibling code.
- `nextDueRepo` compares the server's `fetchedAt` with the page's `Date.now()`. That works while both run on one machine. If the page clock runs 10 minutes ahead, every tick fetches the first repo again. A scenario test made 6 fetches in 6 ticks.

## Verification

- Target: `b3113d9..95fc04d` on `octonato/repo-dashboard`, 4 commits. Head: `95fc04df54c9b8dc69ac6c39b865f2ac773dd340`. The checkout was clean at that head.
- Runs in the checkout (`app/`):
  - `node --test core/dashboard/dashboard.test.cjs`: 451 pass, 0 fail.
  - `cargo test --locked --all-targets`: every suite passes, including the core library suite (258 tests, 10 of them in `repo_github`). The PTY and terminal tests fail inside the sandbox with `openpty: Operation not permitted`, so I ran this command outside it.
  - `cargo fmt --all -- --check` and `cargo clippy --all-targets --locked -- -D warnings`: clean.
- Throwaway worktree at the head, `/tmp/claude-502/review-mutation-20261205-1200`, now removed:
  - The mutation for finding 1.
  - Three scenario tests appended to `dashboard.test.cjs`, for finding 2, finding 3 and the clock question.
- Test integrity: the removed tests cover what was removed: the Sessions page, the Terminals page, the header tabs, the org filter and the home view. The edited tests still assert the behaviour that remains: session strip counts, the route after an archive, and back navigation. The removed Sessions-list tests were what drove `runAction` through row buttons and keys. With them gone, no test reaches the dead branches in finding 1.
- Scope: every changed file is part of the task.
- Project rules: `GLOSSARY.md` follows `AGENTS.md`. It adds **Repo tile**, rewrites **Home page** and drops the removed terms.
