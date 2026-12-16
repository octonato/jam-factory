NEEDS WORK

## Findings

1. **should-fix**: `app/tui/src/app.rs:808` (`first_issues_listing`), with `app/tui/src/ui.rs:497`.
   If an issue listing fails, the TUI never lists that repo again by itself, and the Issues tab shows `Loading…` for good.
   `issue_requests` keeps the repo after the failure, and `issues` never gets an entry for it. So `first_issues_listing` returns `None` from then on. The error only goes to `action_error` (`app/tui/src/run.rs:269`), and the next key or click clears it (`app.rs:552`). The tab then says `Loading…` while nothing is listing.
   Common triggers include a repo with issues disabled (`gh` fails with "the 'o/r' repository has disabled issues"), `gh` not logged in, a network error, or the 120 s `LIST_TIMEOUT`. The only way out is Enter on a main line, and the tab gives no hint of it. The PRs tab works differently: the poll lists again every cycle and sets the poll error again each time.
   **Evidence:** I added a probe test to `ui.rs` in a throwaway worktree at HEAD. It focuses pane 3 and presses `]`, which gives `ListIssues`. It then calls `set_action_error("gh: not logged in")` and presses `[`, `]`, `Down` and `j`. Output:
   ```
   PROBE later actions: [None, None, None, None]
   PROBE error: None
   PROBE pane: ["╭ [3]-PRs - Issues · Jam Factory ───…╮", "│ Loading…  …│", …]
   test ui::tests::review_probe_a_failed_issue_listing ... ok
   ```
   No later key asks for a new listing, the error is gone, and the tab still shows `Loading…`.

2. **nit**: `app/tui/src/actions.rs:346`, `actions.rs:731` and `app/tui/src/client.rs:688`.
   The TUI fixtures pair the title `feat(tui): add issues` with the slug `add-issues-12`. That is the slug rule commit 8aef2cf reverted. The server now gives `feat-tui-add-issues-12` (`app/core/src/server/issues.rs:407`), so these fixtures mislead a reader about the rule.

3. **nit**: `ui.rs:618`, `ui.rs:1976`, `app.rs:1351` and `app.rs:1361`.
   These doc comments still say "PRs pane". The change dropped that term from `GLOSSARY.md` and renamed the comments next to them to "PRs tab" or "pane 3", but missed these four.

## Questions

- Nothing refreshes the Issues tab on its own. Each repo gets one listing per session, and `⌘r` lists only PRs. A new issue on GitHub only shows after Enter on a main line. Is that the intended behaviour?
- Commit fc27165 changes `slug`, and its message says the Desktop issue view gets the new names. Commit 8aef2cf reverts that change. If the branch is merged without a squash, the history holds a Desktop behaviour change and its revert. Do you plan to squash the branch?

## Verification

- **Target:** `0242e9c..HEAD` on `octonato/issues-listing`. I reviewed HEAD `8aef2cfe47ded6a7f3b9c4d150ed2815300f2cfe`.
- **Where I ran things:** a throwaway worktree at HEAD, with toolchain 1.95.0 and a separate target dir. I removed the worktree afterwards, and the checkout is still clean.
- **`cargo test -p jam-board-core`:** 373, 53 and 12 tests passed. These include the new list tests in `issues.rs` and the worktree issue-note tests.
- **`cargo test -p jam-board`:** 318 passed and 1 failed, `poll::tests::a_poll_sends_the_agent_states`. That test fails the same way at base 0242e9c from the same folder. The cause is the environment (the worktree sits under `/tmp`), not this change.
- **`cargo fmt --all -- --check` and `cargo clippy -p jam-board -p jam-board-core --all-targets -- -D warnings`:** both clean.
- **Finding 1:** I confirmed it with the probe test above, then removed the probe.
- **Desktop stays unchanged:** `app/core/dashboard/` has no changes. Across the range, `slug` ends up identical to base. The `/api/issues/view` reply keeps its shape, and its tests pass.
- **Checked and fine:**
  - The TUI stays responsive. Each `ListIssues` runs through `spawn_action` on its own thread, including the first listing that `apply` returns.
  - Only the server talks to GitHub. The client calls `/api/issues`, and `o` reuses the existing `Browse` action.
  - `issue_matches` covers the number, the title, the author and the assignees.
  - `t` sends the server slug with `&issue=N`.
  - The two changed test expectations are justified. The help line count `48 + 8 + 7` matches the new sections. The help test screen grows from 50 to 70 rows so the larger help fits.
  - The new `GLOSSARY.md` entries follow `AGENTS.md`.
- **Not run:** the dashboard node test (its file is unchanged) and a live run against GitHub.
