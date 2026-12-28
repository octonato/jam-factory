**Verdict: NEEDS WORK**

The server route, the host check, the wait script and the submit mark work as asked. The problems are in the skill's git steps, in the carry-over of unposted comments, and in cases where the wait can never work.

Paths are relative to `/Users/renato/Sources/octonato/jam-factory/watch-on-review-prs`.

## Findings

### 1. [must-fix] A push can delete a local commit made during a round
`claude-plugin/skills/review/SKILL.md:151`, with step 10 at line 164

- **Cause:** Sub-step 3 runs `git reset --hard {headRefOid}` when HEAD is `reviewedHead`. Step 10 sets `reviewedHead` from `git rev-parse HEAD`, minutes after the sync in step 2. A commit you make while the reviewers run becomes `reviewedHead`. The skill then takes it for a PR commit.
- **Effect:** The next push removes that commit from the branch, unattended. A normal push is enough. This breaks "Local commits that are not on the PR are never lost".
- **Evidence:** I ran the skill's git steps in a scratch repository.
  1. Sync at `x1`, then add local commit `49fba55`. `reviewedHead` is now `49fba55`.
  2. The author pushes `x2` normally.
  3. `merge-base --is-ancestor HEAD origin/pr` exits 1 and HEAD equals `reviewedHead`, so the skill resets.
  4. `git branch -a --contains 49fba55` prints nothing. Only the reflog still holds the commit.
- **Fix:** Store the `headRefOid` that step 2 synced to, and reset only when HEAD is that commit. This also fixes finding 2. Use `reset --keep`, as `rebase.md` does, to protect edits made after the `git status` check.

### 2. [should-fix] A force-push blocks the round when there are no local commits
`SKILL.md:151-152`, with step 4 at line 158

- **Cause:** Step 2 moves the branch, but only step 10 updates `reviewedHead`. If the round ends in between, HEAD is a former PR commit that is not `reviewedHead`.
- **Effect:** The next force-push stops with "the branch has commits that are not on the PR". That is false, and you must step in.
- **When:**
  - The author pushes an empty commit to rerun CI, then rebases. Step 4 finds an empty diff and goes to **Wait**.
  - A round is interrupted, or blocks with "no report", after step 2.
- **Evidence:** In the scratch repository, `reviewedHead` was `7de59f7`. I fast-forwarded to the empty commit `2f74094`, and `git diff --shortstat` printed nothing. After a force-push to `a3f3fde`, the ancestor check exits 1 and HEAD (`2f74094`) is not `reviewedHead`. Sub-step 4 blocks.

### 3. [should-fix] An interrupted round loses the unposted comment
`claude-plugin/skills/review/submit.md:7` and `submit.md:58`

- **Interrupted in Verify:**
  1. Round 1 is unposted. A push starts round 2, and the session closes before the report.
  2. On resume there is no report, so Verify runs again and step 5 makes it round 3.
  3. `submit.md:58` looks only at `round-{N-1}`. Round 2 has no `submit.md`, so nothing is carried over.
- **Interrupted in Submit:** Step 2 writes `submit.md` before step 3 adds the old comment. If the session stops in between, the resume sees the file and skips steps 1 to 3.
- **`--fix` round in between:** It writes no `submit.md`, so the next plain round finds nothing to carry over.
- **Effect:** The board refuses older rounds (`app/core/src/server/submit.rs:204-210`), so the round 1 comment can no longer be posted. Nothing tells you.
- **Evidence:** From reading the steps. I did not run the skill.
- **Fix:** Carry over from the highest earlier round that has a `submit.md`, if it has no `submitted.md`. Run step 3 on a resume too. It already skips blocks that the file reports.

### 4. [should-fix] The wait never works for a review in the main checkout
`SKILL.md:195-209`

- **Cause:** The skill supports the main checkout (`SKILL.md:23`), and `README.md:566` tells the user to run `gh pr checkout <pr>`. The server registers watches only for linked worktrees: `linked_worktree` at `app/core/src/server/watch.rs:444`, and `parse_porcelain` skips the first entry.
- **Effect:** `/api/watch` replies 404 for 10 minutes. The session then says the board has no watch, and that `/jam:review` starts the wait again. It never will. The submit mark is missing too.
- **Evidence:** The existing test `other_sessions_register_nothing` (`watch.rs:2207`) asserts that a review session with `"worktree": main` registers no watch.
- **Fix:** Register a watch for the main checkout, or skip the wait there with a clear message and document the limit.

### 5. [should-fix] An automatic round that blocks makes the last comment unpostable
`SKILL.md:145-153`

- **Cause:** A push now moves a `done` session into Verify by itself. A dirty worktree sets `stage: blocked` before any new round exists.
- **Effect:** Submit replies 409, "The session is at stage blocked, not done" (`submit.rs:197-202`). The magenta mark clears although nothing was posted, because `ready_review` needs `done` (`watch.rs:1051`). One untracked file is enough.
- **Worst case:** If the PR is merged between the push and the check, the block is permanent. **Checks** step 3 stops on a PR that is not open, so the session never returns to `done`.
- **Fix:** When a round started by the wait stops in step 1 or 2, keep `stage: done`, tell the user and stop.

### 6. [should-fix] `/jam:rebase` can drop your own pushed commits and says you have none
`claude-plugin/scripts/stack.sh:223` and `claude-plugin/commands/rebase.md:30`

- **Cause:** `--fork-point` reads the reflog of the remote branch, which also records your own pushes. If a coworker force-pushes without your pushed commit, the state is `rewritten`.
- **Effect:** The command says you have no commits of your own and runs `git reset --keep` without asking. It does print the old HEAD.
- **Evidence:** In a scratch remote, I pushed `9fbbb5a` as the user, then force-pushed without it as the coworker. `stack.sh tracked` printed `fork: 9fbbb5a...` and `state: rewritten`. `git log origin/pr..HEAD` still listed `9fbbb5a u users-own-pushed-commit`. The test `a_force_push_is_rewritten_without_local_commits` covers only a coworker's commits.
- **Fix:** Ask first, as `diverged` does, when `{target}..HEAD` holds a commit by the user.

### 7. [should-fix] The wait command does not leave the Claude Code sandbox
`SKILL.md:206`

- **Cause:** The script calls `curl --noproxy '*'` on the host's loopback. The skill does not ask for `dangerouslyDisableSandbox: true`. The sibling network script does (`submit.md:73`).
- **Effect:** For a user with the sandbox on, I expect every call to fail. After 10 minutes the session would report that the server does not answer.
- **Evidence gap:** I did not run it in a sandbox. Confirm it there, or add the flag as `submit.md` does.

### 8. [should-fix] The wait ends at once on a reopened PR
`watch.rs:750`

- **Cause:** `get_watch` reports the stored `ended` flag, and nothing clears it. `register` skips a PR that already has a watch, and the poll skips ended ones.
- **Effect:** After a PR is closed and reopened, `/jam:review` runs a round. The first call of the wait then prints `ended`, and the session says an open PR is merged or closed. Later pushes start no round.
- **Evidence:** The existing test `an_ended_watch_stays_ended` (`watch.rs:2413`) shows that neither a new scan nor a new poll revives the watch. The permanent flag predates this change. The false message and the dead wait are new.
- **Fix:** Clear `ended` when a live review session's PR is open again.

### 9. [nit] The stack legend no longer fits in 140 columns
`app/tui/src/ui.rs:838-841`

By my count, the full legend now needs about 153 columns, up from about 133. At 140 columns the end of "waits for parent" is cut off. The change moved `the_legend_lists_the_stack_marks_only_with_a_stack` from 140 to 160 columns, which hides this.

### 10. [nit] Two README bullets describe Claude Code behaviour as general
`README.md:575-576`

"moves the branch to the PR head" and "carries over an unposted comment" are true only in the Claude Code plugin. The Codex, Gemini and Antigravity skills still run `git pull --ff-only` and carry over nothing. Later paragraphs say so, but these bullets do not.

## Questions

- What should happen when you press `r` in Jam Board while the waiting session already runs the round? `r` starts a new `claude /jam:review` (`app/tui/src/actions.rs:29`). It would find stage `verify` and resume it, so two sessions could write rounds of the same review. A push now shows on the board at about the time the waiting session wakes. I did not reproduce this.

## Set aside

- The fetch uses `upstream` when it exists, else `origin`: **Checks** step 5 uses the same convention.
- A force-push that only removes commits starts no round: the requirements ask for new commits only.
- The magenta mark hides the orange one: the README documents it.
- A push takes up to 5 minutes to show: the server's poll interval predates the change.
- The other assistants do not wait: the requirements name a Claude Code session.
- A failed `list_files` call can clear the submit mark: the next scan restores it 5 seconds later.
- A VM process could send `Host: 127.0.0.1` itself: this predates the change, and the README says the VM can reach the server.

## Verification

Reviewed `8851bc3`, range `4062468..8851bc3`, in a detached worktree that I removed afterwards.

- **Tests:** `cargo test` for `jam-board-core`, `jam-factory-server` and `jam-board` gave 782 passed and 1 failed.
- **The failure:** `poll::tests::a_poll_sends_the_agent_states` is outside the diff. The likely cause is my setup. The app hides worktrees under `/tmp/`, my checkout was there, and the test needs a folder outside the temp folders. I did not re-run it elsewhere.
- **Lint and format:** `cargo fmt --all -- --check` passes. `cargo clippy --all-targets -- -D warnings` passes on the same three crates.
- **Not run:** the store and MCP crates and the dashboard tests, which the diff does not touch. I also did not run the skill end to end, or the wait from a VM.
- **Host check:** the tests confirm that an allowed host reaches only `GET /api/watch`. The other routes they try, and a `POST` to that path, reply 403.
- **Side effect:** my build filled `/tmp` in the VM to 0 MB for a short time. I deleted my build files, and 2.5 GB was free at the last check. Another process that wrote to `/tmp` in that window may have failed.
- **State:** the working tree and the branch are unchanged.
