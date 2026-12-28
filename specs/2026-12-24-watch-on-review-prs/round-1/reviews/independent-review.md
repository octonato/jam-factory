**Verdict: NEEDS WORK**

The server route, the host check, the wait script, `stack.sh tracked` and the submit mark work as intended and are well tested. The problems are in the review skill's branch sync and in the cases where the server has no live watch.

## Findings

### 1. [must-fix] A local commit can be recorded as `reviewedHead`, and the next push then drops it

`claude-plugin/skills/review/SKILL.md:151`, with `SKILL.md:164`

Verify step 2 treats "HEAD is `reviewedHead`" as proof that the branch has no local commits, and runs `git reset --hard`. Step 10 sets `reviewedHead` to whatever HEAD is when the report is done, and does not check it against the PR head. HEAD can hold a local commit at that point in two ways:

- The user commits in the worktree while the reviewers run. Rounds now start without the user, so this is easier to hit.
- Verify is interrupted after `report.md` is written, the user commits, and `/jam:review` resumes. The resume skips to step 9, past the sync in step 2.

The next push, even a normal one, then resets the branch. The skill also says that the author rewrote the branch, which is false. The requirement says local commits are never lost. The commit stays only in the reflog, and the skill prints the old HEAD.

Evidence: I replayed the git commands of step 2 on scratch repositories, with a local commit as `reviewedHead` and a normal push by the author:

```
Case A: local commit made before Verify step 10, then a normal push
  2.3 reset --hard
  local commit still on the branch: no
```

### 2. [should-fix] The wait never works for a review in the main checkout

`app/core/src/server/watch.rs:444`, reached from `SKILL.md:191`

`register` finds the worktree with `linked_worktree` (`app/core/src/server/worktrees.rs:505`), which searches only linked worktrees. A review session in the main checkout gets no watch, so `GET /api/watch` replies 404 forever. `SKILL.md:23` and `claude-plugin/skills/take/state.md` both allow the main checkout, and the README tells the user to run `gh pr checkout <pr>` and then `/jam:review`.

The session says it waits. After 10 minutes it reports `the board has no watch for PR {n}` and says that `/jam:review` starts the wait again. That fails the same way.

Evidence: a probe test in a throwaway worktree scanned a review session whose `worktree` is the main checkout, then called `get_watch`. It returned `404`, not `200`.

### 3. [should-fix] A push with an empty diff makes the next force-push block

`SKILL.md:158`

Verify step 2 fast-forwards HEAD to the pushed commit. When step 4 finds an empty diff, it goes to **Wait** and leaves `reviewedHead` at the old commit. HEAD and `reviewedHead` now differ, although the user has no local commits. The next force-push fails the `HEAD is reviewedHead` test, and the round blocks with "the branch has commits that are not on the PR". That reason is false, the wait ends, and the user must refresh by hand. This is the problem the change set out to remove.

A common trigger is an empty commit to restart CI, followed by an amend or a rebase.

Evidence, from the same replay:

```
Case B: empty commit pushed, then amended and force-pushed
 push 1:
  2.2 fast-forward
  step 4 shortstat of reviewedHead..HEAD: '' (reviewedHead stays)
 push 2 (force):
  2.4 blocked: the branch has commits that are not on the PR
```

### 4. [should-fix] An interrupted Submit loses the unposted comment of the last round

`claude-plugin/skills/review/submit.md:7`

Step 2 writes `submit.md`. Step 3 then reads the code for each old block and copies the unposted ones in. If the session stops between the two, the resume at stage `submit` finds `submit.md`, uses it as it is and skips steps 1 to 3. The old findings are never carried over, and nothing says so. Jam Board can post only the latest round, so they cannot be posted.

Failing scenario:

1. Round 1 has an unposted comment with finding A.
2. A push starts round 2, which writes finding B to `round-2/submit.md`.
3. The session is interrupted during step 3.
4. `/jam:review` resumes at `submit`, skips step 3 and finishes. `round-2/submit.md` holds only B.

### 5. [should-fix] After a PR is closed and reopened, the wait says it is closed

`app/core/src/server/watch.rs:750`

An ended watch never becomes live again: `poll_main` skips ended watches, and `register` adds no second watch for the same PR. The new route returns that stale `ended: true`. When the server saw the PR closed and the author reopens it, `/jam:review` runs a round, because GitHub says `OPEN`. The wait then ends at once with "the PR is merged or closed". No later push starts a round while the worktree exists.

The sticky state is older than this change. The false message and the dead wait are new.

Evidence: a probe test polled an ended watch with the PR listed as open with a new head, then scanned its live session. `get_watch` still returned `{"head":"aaa","ended":true}`.

### 6. [nit] The stack legend no longer fits on terminals of 133 to 152 columns

`app/tui/src/ui.rs:840`

The new `▲ review to submit` label widens the full legend from 133 to 153 columns, so its last stack labels are cut there. `the_legend_lists_the_stack_marks_only_with_a_stack` (`ui.rs:2807`) moved from a 140-column to a 160-column screen to keep passing.

## Questions

- `submit.md` runs `fetch-comments.sh` with `dangerouslyDisableSandbox: true`. `SKILL.md:206` does not say this for `wait-for-push.sh`, which calls the server directly with `curl --noproxy '*'`. Does the wait reach the server when Claude Code's sandbox is on? If not, it fails only after 10 minutes, with "does not answer". The script reached a local server from my shell, so I have no failing run.
- When the server cannot reach GitHub, such as after an expired `gh` login, `/api/watch` still replies 200 with the old head. The wait then runs on with no message. Is that acceptable?

## Verification

- **Target**: `40624684d100fd394608a17977dd1d2f75bef6ba..8851bc3cdad50b020d2aaf5105531d1103103b55`, on Linux aarch64 with Rust 1.95.0.
- **Tests**, run from the checkout with a separate build folder, all passed: `jam-board` (383 unit tests, plus 16 agent hook, 19 stack script and 12 wait script tests), `jam-board-core` (286 unit, 44 server, 12 version script) and `jam-factory-server` (7 startup).
- An earlier run of all crates in a throwaway worktree under `/tmp` had one failure, `poll::tests::a_poll_sends_the_agent_states`. That test needs a folder outside the temp folders, and it passes from the checkout. Another process shared that run's build folder, so I rely on it only for `jam-factory-mcp`, `jam-factory-store` and `jb`, which this change does not touch.
- `cargo fmt --check` is clean. I did not run clippy, the dashboard's node tests or anything on macOS.
- **Probes**: two added tests in a throwaway worktree, for findings 2 and 5, both failed as described. A shell replay of Verify step 2 gave the output in findings 1 and 3. Finding 4 comes from reading the procedure.
- I did not run the skill end to end against a real PR, or from a VM against a real host.
- **Test integrity**: the changed assertions are stricter or follow the new reply field, except the legend test in finding 6.
- **Scope and rules**: every changed file belongs to the task. `GLOSSARY.md` defines the new terms, as `AGENTS.md` asks.
