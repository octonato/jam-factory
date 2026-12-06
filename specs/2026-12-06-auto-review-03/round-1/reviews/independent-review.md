NEEDS WORK

## Findings

1. **should-fix**: `app/core/src/server/watch.rs:185` (`register`), with `watch.rs:233` (`poll_main`) and `watch.rs:341` (`run`)
   An ended watch comes back on the next scan, so a merged or closed PR gets polled every 5 seconds.
   - A watch ends when `poll_main` sees the PR as merged or closed. `register` only skips archived sessions and missing worktrees, so it adds the watch back 5 s later.
   - The re-added watch sets `added`, and `run` polls GitHub at once. The poll ends the watch again, and the cycle repeats.
   - Each cycle runs `gh pr list` (100 PRs, 17 fields) for every watched main checkout, plus `gh pr view`. It also writes `~/.jam-factory/watches.json` twice.
   - This is the common path. Archiving is manual, and the user often keeps the worktree after the merge. The loop runs until the user archives the session or removes the worktree. It uses up the GitHub API budget and shows nothing on screen.
   - Evidence: I added a probe test in a throwaway worktree. It scans a live review session of PR 12, then polls with `gh pr list` → `[]` and `gh pr view` → `MERGED`. The list is then empty. A second `scan` returns `added == true` and lists `Watch { number: 12, head: None, .. }` again. The probe failed with `the next scan re-registers the ended watch`.

2. **should-fix**: `app/core/src/server/refresh.rs:113`, with `watch.rs:115`
   After a refresh, the dot compares the new HEAD with an old PR head, so it can show even though the worktree already holds the newest commit.
   - The refresh stores the new local HEAD. It throws away the PR head it just read from `gh pr view`. The notify rule compares the local HEAD with the head from the last poll.
   - When the author pushed after the last poll, the refresh brings the worktree to the newest head. The dot then appears, or stays, for up to 5 minutes, until the next poll.
   - This breaks the requirement "Refreshing the branch to the PR head clears the dot". The same false dot shows after the review skill's verify-stage `git pull --ff-only`, or after a pull in a terminal.
   - Evidence: a probe test in the throwaway worktree. The watch has `head: Some("old")` and local HEAD `old`, so there is no dot before the refresh. `post_with` then fast-forwards to the PR head `aaa` and returns 200. After that, `notifications()` returns `[Notification { number: 12, head: "old", .. }]`.

3. **nit**: `watch.rs:233` / `watch.rs:372` (`is_closed`)
   A watched PR outside the first 100 open PRs never notifies. The poll lists only the first 100 (`gh pr list --limit 100`), so `poll_main` never records that PR's head. The poll also runs `gh pr view --json state` for it every time, and drops the head. Asking for `state,headRefOid` in that call fixes both. The worktree card and the repo tile would then work for such a PR.

4. **nit**: `README.md:260`
   The README says more than the code does. It says "Any live review session watches its PR". Only sessions on a linked worktree of a configured main checkout do. It says "moves past", but the rule is "differs from". It names `x` only on the worktree page, but `x` also works on its session items.

## Questions

- The notify rule is `head != local`, not "the head moved past the local HEAD". A local commit on the review worktree, or a worktree switched to another branch, shows the dot until the user dismisses it. Is that intended? An ancestor check during the scan (`git merge-base --is-ancestor <head> HEAD`) would match "moved past". It would also cover the terminal-pull case of finding 2.
- No test covers the `run` loop: the 5 s scan, the poll after a new watch, and the stop flag. Mutating `added || polled.elapsed() >= POLL_EVERY` would go unnoticed.

## Verification

- Target: commits `11ac6c4..5359cec` on `octonato/auto-review`. Reviewed head: `5359cec5474c32a0ae5af2f3c05675a1bbc6430b`. The checkout was at that head and clean.
- `just test` in `app/`: the dashboard tests passed 498/498. Every cargo test suite passed, including the 18 `server::watch` tests and `a_refresh_clears_the_worktree_notification`. No test was skipped for missing git.
- `just check` in `app/`: `cargo fmt --check` and `clippy -D warnings` are clean.
- Probes: I added two tests in a throwaway worktree at `5359cec` and ran `cargo test -p jam-board-core --lib review_probe`. Both failed as described in findings 1 and 2. I removed the worktree afterwards. The checkout is untouched.
- Test integrity: the changed existing tests only gained the `Watches` argument and the new `head` field of `Pr`. No assertion was weakened.
- Scope: every changed file belongs to the feature.
- Project rules: the change follows the `AGENTS.md` glossary rule. `GLOSSARY.md` defines **Watch** and **Notification dot**.
