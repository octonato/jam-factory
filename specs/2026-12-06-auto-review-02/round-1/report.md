# Verify: commits 43fb45d..9264377 on octonato/auto-review

- target: 43fb45d..9264377
- repo: /Users/renato/Sources/octonato/jam-factory/auto-review
- branch: octonato/auto-review
- head: 9264377
- pr: none
- run: factory:octonato/jam-factory/auto-review/session-20261206-0900-43fb45d/round-1/

## Reviewers

- jam:independent-reviewer: 1060 changed lines
- superpowers:requesting-code-review: 1060 changed lines

## Findings

### F1: The dirty check misses untracked files when `status.showUntrackedFiles=no`
- severity: **must-fix**
- location: app/core/src/server/refresh.rs:122
- source: **jam:independent-reviewer**

`git status --porcelain` follows the user's `status.showUntrackedFiles`. With `no` in the global or repo config, it prints nothing for untracked files. `GitMode::Safe` drops only the system config (app/store/src/git.rs:31). The reset at refresh.rs:171 then overwrites an untracked file at a path that the new PR head tracks.

**Evidence:** I reran the reviewer's git experiment. I built a repo with `status.showUntrackedFiles=no`, a branch diverged from the PR head, and an untracked `notes.txt` that holds `MY LOCAL WORK`. The PR head tracks `notes.txt`. `git -c core.fsmonitor=false -c core.hooksPath=/dev/null status --porcelain` printed nothing. After `git reset --hard <pr>`, `notes.txt` held `pr version`. The tests miss it. The reviewer changed refresh.rs:125 to ignore `??` lines, and all 15 `server::refresh` tests still pass. `refuses_uncommitted_changes` (refresh.rs:475) mixes a modified file with the untracked one. The sibling `ensure_unchanged` in app/core/src/server/commit.rs:259 passes `--untracked-files=all` for the same kind of check.

**Suggested fix:** Pass `--untracked-files=all`, as commit.rs:263 does. Add a test whose status reply holds only a `??` line, and pin the flag in the expected calls. The `reset --keep` from F2 also refuses this case. In my rerun, it failed with "Untracked working tree file 'notes.txt' would be overwritten by merge" and kept the file.

### F2: `reset --hard` discards changes written after the dirty check
- severity: **must-fix**
- location: app/core/src/server/refresh.rs:171
- source: **superpowers:requesting-code-review**

The dirty check runs at refresh.rs:122. Then `gh pr view`, `git fetch` and `gh api` run, which take seconds. `git reset --hard` at line 171 then discards every edit to a tracked file written in that gap. `REFRESH_LOCK` serializes refreshes only, not the agent and editor tabs that write to the same worktree. A commit made in the gap also drops off the branch, because `local_head` is stale.

**Evidence:** The reviewer's script ran a clean status, the fetch and the not-ancestor check, then wrote `f.txt` and ran `reset --hard`. The output was `after reset --hard: f.txt=[1]`, so the edit was gone. I reran it on a branch diverged from the PR head. After an edit to `f.txt`, `reset --hard <pr>` restored `f.txt` to `f`. `reset --keep <pr>` exited 0, kept `edited` and moved HEAD to the PR head. The test at refresh.rs:454 pins `--hard`.

**Suggested fix:** Use `git reset --keep {pr_head}`. Git then checks local changes under the index lock, and refuses instead of discarding them. Map that refusal to 409. Just before the reset, read `git rev-parse HEAD` again and refuse when it differs from `local_head`. Change the test at line 454 to pin `--keep`.

### F3: The PR head comes from `FETCH_HEAD` with no check against `headRefOid`
- severity: **should-fix**
- location: app/core/src/server/refresh.rs:138
- source: **superpowers:requesting-code-review, jam:independent-reviewer**

refresh.rs:138 reads the PR head from the worktree's `FETCH_HEAD`. Any other fetch in that worktree that ends between line 136 and line 138 replaces it. Nothing compares the sha with the PR's `headRefOid`. The refresh then moves the branch to the wrong commit and reports success.

**Evidence:** `FETCH_HEAD` is per worktree: `git rev-parse --git-path FETCH_HEAD` gives `.git/worktrees/auto-review/FETCH_HEAD`. Failing scenario:
1. The user presses `u`. The fetch at line 136 ends.
2. An IDE auto-fetch, or `/jam:review` **Checks** step 5 (`git fetch {remote} {base}`), ends in the same worktree before line 138.
3. `rev-parse FETCH_HEAD` returns the base branch's tip.
4. The local head is not its ancestor, and GitHub has the local head.
5. `reset --hard` moves `fix` to the tip of `main`. The board shows success.

The window is milliseconds, but the result is silent.

**Suggested fix:** Add `headRefOid` to `VIEW_FIELDS`. After the fetch, refuse with 409 when the fetched sha differs from it. The same check also catches a `refs/pull/N/head` that GitHub has not yet updated after a push.

### F4: `refresh_branch` checks the caller's branch name, not the branch that HEAD is on
- severity: **should-fix**
- location: app/core/src/server/refresh.rs:180
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

`check_pr` compares the PR's branch with the `branch` argument. Nothing reads the branch that HEAD is on in `worktree`. When the two differ, the merge at refresh.rs:155 or the reset at line 171 moves whatever branch HEAD is on. The sibling check in app/core/src/server/commit.rs:185 (185-200) compares `rev-parse --abbrev-ref HEAD` with the branch.

**Evidence:** Failing scenario:
1. A refresh of another worktree holds `REFRESH_LOCK`.
2. The user presses `u` on `/o/r/fix`. `post_with` reads `branch = "fix"` from `git worktree list` (refresh.rs:95), then blocks on the lock at line 118.
3. In a tab, the user runs `git switch spike` in that worktree. `spike` is pushed.
4. The lock is released. The status is clean. `check_pr` passes on the stale `"fix"`.
5. HEAD is the tip of `spike`, which is not an ancestor of the PR head. GitHub has it, so `reset --hard` moves `spike` to the head of PR #12.

No commit is lost, because GitHub has them. Still, the wrong branch is rewritten.

**Suggested fix:** Inside the lock, read `git symbolic-ref --short HEAD`. Refuse with 409 when it differs from `branch`. Add a test for the mismatch.

### F5: Every `gh api` failure reads as "commits GitHub does not have"
- severity: **nit**
- location: app/core/src/server/refresh.rs:165
- source: **superpowers:requesting-code-review**

Any error from `gh api` gives the 409 "fix has commits GitHub does not have. A reset would lose them." A rate limit, an auth or SSO error, or a network failure gets the same message. The refusal is safe, but the message is false. Only the appended stderr shows the real cause.

**Suggested fix:** Give this refusal only on "No commit found" (HTTP 422 or 404). Return other errors as 500 with the raw message.

## Dropped

- F6: The message of commit `eb5bd7c` describes the whole feature: fails rule 1: a commit message is not part of the diff. The commit adds `refresh.rs`, registers the module and makes `Head` and `local_branch` in `prs.rs` `pub(super)`. The rest lands in `b95622a`, `526fb8e` and `9264377`. The reviewer notes it matters only when the commits are not squashed.

## Open questions

- Q1 (F3): refresh.rs:136 (136-140) reads the PR head from `FETCH_HEAD`, which any other fetch in the worktree can overwrite. Is that window accepted, or should the refresh cross-check the sha against `headRefOid`?
- Q2: `REFRESH_LOCK` (refresh.rs:37) is held across `git fetch`, `gh pr view` and `gh api`, with no timeout. If one of them hangs, every later refresh blocks, and the card spinner runs until the server restarts. Is that acceptable for the planned auto-review caller? `SUBMIT_LOCK` in app/core/src/server/submit.rs:88 also holds its lock across a `gh` call.
- Q3: `Failure` (refresh.rs:57) carries an HTTP status, 409 or 500, while `refresh_branch` is `pub` for non-HTTP callers. Is that intended?
- Q4 (F2): With `git reset --keep`, an edit to a file that the new head does not change survives. The refresh then succeeds and leaves a dirty worktree at the PR head. Should the refresh accept that, or refuse any change written during the refresh?
- Q5 (F4): Should `refresh_branch` read the branch from HEAD itself and drop the `branch` argument, or keep the argument and refuse on a mismatch?
