NEEDS WORK

## Findings

1. **should-fix**: `prPollMinutes` does not control new-PR checks once `githubUser` is set.
   - **Where**: `app/core/src/server/prs.rs:555` and `app/core/src/server/watch.rs:358` (358-382). Also `README.md:204`.
   - **Cause**: `list_prs` now records new PRs on every listing. The existing watch thread calls `list_prs` for every configured repo when `githubUser` is set. It does this once at start (`watch.rs:750`) and every 5 minutes after (`watch.rs:763`, `POLL_EVERY`).
   - **What goes wrong**, with `githubUser` configured:
     - With `prPollMinutes: 0` or a negative value, the repo still gets new PR marks about every 5 min. `gh pr list` still runs for it.
     - With `prPollMinutes: 30`, the repo is still checked every 5 min.
     - The watch thread checks every repo back to back. So the spread that the `jam-board-prs` thread builds does not hold for most new-PR checks.
     - The `jam-board-prs` thread adds its own `gh pr list` calls on top. This happens whenever its jittered due time comes before the next watch poll.
   - **README**: `README.md:204` says zero "turns polling off". That is not what happens.
   - **Evidence**: I added a repro test to the `watch.rs` tests in a throwaway worktree at 8371aff. It uses a `RepoList` with `/m`, GitHub user `me`, and `poll_intervals` returning `{/m: None}`. It calls `Watches::poll_github` twice, with listings `[1]` and then `[1, 2]`. It asserts that `cache.new_prs()` is empty. Result: FAILED, `left: [NewPrs { repo: "/m", numbers: [2] }]`.

2. **nit**: `app/core/src/server/pr_news.rs:89`. Two listings of one repo that run at the same time and finish out of order lose a new mark for good.
   - **Scenario**: A background `gh pr list` starts before PR 3 opens. A TUI Enter listing starts after PR 3 opens and finishes first. It marks 3 as new and adds 3 to `seen`. Then the older listing records, and `retain` drops 3 from `new`. Because 3 is in `seen`, no later listing marks it again.
   - The window is short. But three sources now list the same repos: the watch thread, `jam-board-prs`, and the TUI's Enter and ⌘r.

3. **nit**: `prs.rs:544` (`--limit 100`) together with `pr_news.rs:67`. In a repo with more than 100 open PRs, the listing leaves out the oldest. When one listed PR closes, the 101st PR enters the listing. It is not in `seen`, so it gets marked as new even though it is old.

4. **nit**: `prs.rs:555`. No test checks that `list_prs` passes the GitHub user to `record`.
   - **Mutation**: change `record(&main.path, &prs, user)` to `record(&main.path, &prs, None)`.
   - **Result**: `cargo test -p jam-board-core --all-targets` passes 366 + 53 + 12 tests, so the mutation survives.
   - Only the `PrNews` unit test `my_own_new_pr_is_not_new` covers the exclusion of the user's own PRs.

## Questions

- `MIN_GAP` (`app/core/src/server/pr_poll.rs:34`) limits `jam-board-prs` to about one poll every 60-75 s, across all repos. With more than about 4 repos at the 5-minute default, each repo's real interval grows to about N × 75 s. Without `githubUser`, this thread is the only background check. Is this cap meant to override `prPollMinutes`?
- The Repos pane PR count includes PRs that a worktree holds. The PRs pane hides them (`app/tui/src/app.rs:859`), so the two numbers differ. A new PR checked out with `c` leaves the PRs pane but keeps the Repos ▲ until Esc. Is that intended?

## Verification

- **Target**: branch `octonato/pr-pane`, `8c98aba..HEAD`, 5 commits. Reviewed at `8371aff9fcdcd62a3eba9e0d6ca4acab374139d8`.
- **Tests**: I ran them in a throwaway worktree at 8371aff, on Linux aarch64 with Rust 1.95.0. Command: `cargo test --locked -p jam-board-core -p jam-board -p jam-factory-store --all-targets --no-fail-fast`.
  - Passed: core lib 366, `tests/server.rs` 53, `version_script` 12, store 218, tui `main` 2, `agent_state_hook` 16.
  - TUI lib: 283 passed and 1 failed, `poll::tests::a_poll_sends_the_agent_states`. The failure comes from where I put the worktree. It was under `/tmp/`, and `Repo::without_temp_worktrees` (`app/tui/src/model.rs:60`) drops `/tmp/` paths. The diff only adds a stub method to `poll.rs`.
- **Lint**: `cargo fmt --all -- --check` is clean. `cargo clippy --all-targets -- -D warnings` on the three crates is clean.
- **Repro and mutation**: finding 1 and finding 4 above. I removed the worktree afterwards, and the checkout is unchanged.
- **Not run**: the dashboard node test, the MCP crate tests, and the TUI by hand.
- **Test changes**: Each replaced modal test matches a real change in behaviour. For example, `3` now focuses the PRs pane, and `o` no longer opens a held checkout because held PRs are hidden. The lookups for the `Author` and `Jam Factory` lines were narrowed because the PRs pane adds a second header and a second title. No assertion was weakened without a matching change in behaviour.
- **Scope and rules**: All 24 files belong to the feature. `GLOSSARY.md` updates PRs pane, New PR mark, Main line, Filter and Repos pane, as `AGENTS.md` requires.
