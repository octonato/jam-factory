# Verify: 40624684d100fd394608a17977dd1d2f75bef6ba..HEAD

- target: 40624684d100fd394608a17977dd1d2f75bef6ba..HEAD
- repo: /Users/renato/Sources/octonato/jam-factory/watch-on-review-prs
- branch: octonato/watch-on-review-prs
- head: 8851bc3
- pr: none
- run: factory:octonato/jam-factory/watch-on-review-prs/session-20261224-1732-c76cb01/round-1/

## Reviewers

- jam:independent-reviewer: 1544 changed lines
- jam:requirements-reviewer: 1544 changed lines

## Findings

### F1: A push can remove a local commit made during a round
- severity: **must-fix**
- location: claude-plugin/skills/review/SKILL.md:151
- source: **jam:independent-reviewer, jam:requirements-reviewer**

Verify step 2 runs `git reset --hard {headRefOid}` when HEAD is `reviewedHead`. It takes that as proof that the branch has no local commits. But step 10 (SKILL.md:164) sets `reviewedHead` from `git rev-parse HEAD` at the end of the round, and never compares it with the PR head. A commit you make during the round becomes `reviewedHead`, and the next push removes it from the branch with nobody at the keyboard.

**Evidence:** Both reviewers replayed the git steps on scratch repositories and got the same result.

1. Step 2 syncs the branch to `x1`. You add a local commit while the reviewers run. Step 10 records that commit as `reviewedHead`.
2. The author pushes `x2` normally, on top of `x1`.
3. HEAD is not an ancestor of `x2`, and HEAD equals `reviewedHead`. The skill runs `git reset --hard`.
4. `git branch -a --contains {local commit}` prints nothing. Only the reflog still holds the commit.

The same happens when Verify stops after `report.md` is written, you commit, and `/jam:review` resumes. The resume skips to step 9, past the sync (SKILL.md:143).

**Suggested fix:** Record the PR head that step 2 synced to in its own field of `session.json`. Reset only when HEAD is that commit. Keep `reviewedHead` for the scope. Use `git reset --keep`, as claude-plugin/commands/rebase.md:30 does, to protect edits made after the `git status` check. This also fixes F6 when step 2 records the head on every sync.

### F2: The wait never works for a review in the main checkout
- severity: **should-fix**
- location: app/core/src/server/watch.rs:444
- source: **jam:independent-reviewer, jam:requirements-reviewer**

`register` finds the session's worktree with `linked_worktree`, which knows only linked worktrees. A review session in the main checkout gets no watch, so `GET /api/watch` always replies 404. SKILL.md:23 allows the main checkout, and README.md:566 tells the user to run `gh pr checkout <pr>` without asking for a worktree.

**Evidence:** `parse_porcelain` (app/core/src/server/repos.rs:222) skips the first entry of `git worktree list`, which is the main checkout. The existing test `other_sessions_register_nothing` (watch.rs:2207) asserts that a review session with `"worktree": main` registers no watch. The independent reviewer's probe test got `404` from `get_watch` for such a session. The user sees "the session waits". After 10 minutes the session reports `the board has no watch for PR {n}` and says that `/jam:review` starts the wait again. That wait fails the same way.

**Suggested fix:** Register a watch for a review session in the main checkout. Or add the main checkout to the cases that skip the wait, with a message that says why, and document the limit in the README.

### F3: The wait says a reopened PR is merged or closed
- severity: **should-fix**
- location: app/core/src/server/watch.rs:750
- source: **jam:independent-reviewer, jam:requirements-reviewer**

`get_watch` returns the stored `ended` flag, and nothing clears that flag. After a PR is closed and reopened, `/jam:review` runs a round, because GitHub says `OPEN`. The wait then ends on its first call and tells the user the PR is merged or closed. No later push starts a round.

**Evidence:** `poll_main` skips ended watches, and `register` adds no second watch for the same PR (watch.rs:475). The existing test `an_ended_watch_stays_ended` (watch.rs:2413) shows that neither a scan nor a poll revives the watch. The independent reviewer's probe polled an ended watch with the PR open at a new head. `get_watch` still returned `{"head":"aaa","ended":true}`. The permanent flag predates this change. The false message and the dead wait are new.

**Suggested fix:** Clear `ended` when a live review session's PR is in the list of open PRs again. Let the poll check the ended watches of live review sessions for that.

### F4: `/jam:rebase` can drop your own pushed commits and says you have none
- severity: **should-fix**
- location: claude-plugin/scripts/stack.sh:223
- source: **jam:requirements-reviewer**

`stack.sh tracked` prints `rewritten` when the fork point is HEAD. `git merge-base --fork-point` reads the reflog of the remote branch, and that reflog also records your own pushes. When a coworker force-pushes without a commit you pushed, the state is `rewritten`. The command then says you have no commits of your own and runs `git reset --keep` without asking (rebase.md:30).

**Evidence:** The requirements reviewer pushed `9fbbb5a` as the user in a scratch remote, then force-pushed without it as the coworker. `stack.sh tracked` printed `fork: 9fbbb5a...` and `state: rewritten`. `git log origin/pr..HEAD` still listed `9fbbb5a`. The code agrees: the reflog entry of the push makes HEAD the fork point (stack.sh:215). The test `a_force_push_is_rewritten_without_local_commits` (app/tui/tests/stack_script.rs:417) covers only a commit that the coworker amended.

**Suggested fix:** In the `rewritten` case, list `git log {target}..HEAD`. When it holds a commit by the user, show the list and ask before the reset, as the `diverged` case does.

### F5: A round started by a push can block the session and its unposted comment
- severity: **should-fix**
- location: claude-plugin/skills/review/SKILL.md:145
- source: **jam:requirements-reviewer**

A push now moves a `done` session into **Verify** with no action from the user. Steps 1 and 2 set `stage: blocked` on a dirty worktree or a PR that is not open. This happens before any new round exists. The last round's comment was ready to post, and now the board refuses it.

**Evidence:** `git status --porcelain` lists untracked files, so one untracked file is enough. Submit then replies 409, `The session is at stage blocked, not done` (app/core/src/server/submit.rs:200). The magenta mark clears although nothing was posted, because `ready_review` needs stage `done` (watch.rs:1046). To post the comment, the user must clean the worktree and run another round, which carries it over. If the PR is merged between the push and the check, the session cannot leave `blocked`: **Checks** step 3 (SKILL.md:101) stops on a PR that is not open.

**Suggested fix:** When a round that the wait started stops in step 1 or 2, leave `stage: done`. Tell the user why the round did not start, and that `/jam:review` runs it.

### F6: A force-push blocks the round although the branch has no local commits
- severity: **should-fix**
- location: claude-plugin/skills/review/SKILL.md:158
- source: **jam:independent-reviewer, jam:requirements-reviewer**

Step 2 moves the branch, but only step 10 updates `reviewedHead`. When the round ends in between, HEAD is a former PR commit that is not `reviewedHead`. The next force-push then blocks with "the branch has commits that are not on the PR", which is false. The wait ends, and the user must refresh the branch by hand.

**Evidence:** Both reviewers replayed this case on scratch repositories with the same result.

1. The author pushes an empty commit to rerun CI. Step 2 fast-forwards to it. Step 4 finds an empty diff and goes to **Wait**. `reviewedHead` stays at the old commit.
2. The author amends or rebases, and force-pushes.
3. HEAD is not an ancestor of the new head, and HEAD is not `reviewedHead`. Sub-step 4 (SKILL.md:152) blocks.

A round that stops after step 2, by an interruption or with "no report" (SKILL.md:162), leaves the same state.

**Suggested fix:** Use the field from F1. Step 2 records the PR head after every successful sync, also when the round then finds nothing to review.

### F7: The wait command does not leave the Claude Code sandbox
- severity: **should-fix**
- location: claude-plugin/skills/review/SKILL.md:206
- source: **jam:requirements-reviewer, jam:independent-reviewer**

The skill starts `wait-for-push.sh` without `dangerouslyDisableSandbox: true`. The script calls the host's loopback with `curl --noproxy '*'`, so it cannot use a sandbox proxy either. The sibling network script asks for the flag (claude-plugin/skills/review/submit.md:73). With the sandbox on, the user learns about the failure only after 10 minutes, with a message that blames the server.

**Evidence:** I ran the script against a stub server on `127.0.0.1:48731`. In a plain shell it printed `pushed bbbb...`. Under `bwrap --unshare-net`, which removes access to the host's network, it printed `unavailable jam-factory-server does not answer on 127.0.0.1:48731`. This run simulates the sandbox. Nobody ran the skill in Claude Code's own sandbox.

**Suggested fix:** Tell the skill to pass `dangerouslyDisableSandbox: true` with `run_in_background: true`, as submit.md does for `fetch-comments.sh`.

### F8: A resumed Submit skips the carry-over of the unposted comment
- severity: **should-fix**
- location: claude-plugin/skills/review/submit.md:7
- source: **jam:independent-reviewer, jam:requirements-reviewer**

Step 2 writes `submit.md`, and the new step 3 then copies the unposted blocks of the last round into it. When the session stops between the two, the resume finds `submit.md` and skips steps 1 to 3. The old findings are lost from the comment, and nothing says so.

**Evidence:** This follows from the steps. Nobody ran the skill.

1. Round 1 has an unposted comment with finding A.
2. A push starts round 2. Step 2 writes finding B to `round-2/submit.md`.
3. The session stops during step 3, while it reads the code for A.
4. `/jam:review` resumes at stage `submit`. `submit.md` exists, so it goes to step 4.
5. The comment holds only B. The board refuses round 1, because it is not the latest round (submit.rs:208).

**Suggested fix:** On a resume, skip only steps 1 and 2. Step 3 is safe to run again, because it skips the blocks that the file already reports.

### F9: The carry-over looks only at the round just before
- severity: **should-fix**
- location: claude-plugin/skills/review/submit.md:58
- source: **jam:requirements-reviewer**

Step 3 reads only `round-{N-1}/submit.md`. When the round before has no `submit.md`, the unposted comment of an earlier round is dropped without a message. The README says that the new comment carries over the findings and questions of the last one.

**Evidence:** This follows from the steps. Nobody ran the skill.

1. Round 1 has an unposted comment. A push starts round 2, and step 5 sets `round: 2`.
2. You close the Claude session before `round-2/report.md` exists.
3. `/jam:review` resumes at `verify`. There is no report (SKILL.md:143), so step 5 adds one again (SKILL.md:159). The round is now 3.
4. Step 3 looks for `round-2/submit.md`, finds none and goes to step 4. The round 1 comment is lost, and the board refuses to post it.

A `--fix` round between two plain rounds has the same effect, because it writes no `submit.md`.

**Suggested fix:** Take the highest round below N that has a `submit.md`. Carry its blocks over when that round has no `submitted.md`.

### F10: Two README bullets describe Claude Code behaviour as general
- severity: **nit**
- location: README.md:575
- source: **jam:requirements-reviewer**

The `verify` bullet says the factory moves the branch to the PR head. The `submit` bullet says it carries over an unposted comment. The Codex, Gemini and Antigravity skills still run `git pull --ff-only` and carry over nothing. A Codex user who trusts the second bullet starts a new round and can no longer post the last comment. Later paragraphs name Claude Code, but these bullets do not.

**Suggested fix:** Add "In Claude Code" to the two new parts, as the `done` bullet does.

### F11: The stack legend no longer fits on terminals of 133 to 152 columns
- severity: **nit**
- location: app/tui/src/ui.rs:840
- source: **jam:independent-reviewer, jam:requirements-reviewer**

The new `▲ review to submit` label widens the full legend from 133 to 153 columns, borders included. On a narrower terminal, the end of the stack legend, such as `… waits for parent`, is cut off. The test `the_legend_lists_the_stack_marks_only_with_a_stack` (ui.rs:2807) moved from a 140-column to a 160-column screen, so it no longer shows this.

**Suggested fix:** Shorten the labels until the full legend fits in 140 columns, such as `▲ to submit`, and move the test back to the 140-column screen.

## Dropped

## Open questions

- Q1 (F2): Should the wait support a review in the main checkout, or should the skill skip the wait there and say so?
- Q2 (F3): Should a reopened PR get a live watch again? The test `an_ended_watch_stays_ended` pins the current behaviour.
- Q3 (F4): Does "commits of my own" include commits you already pushed? If so, should `/jam:rebase` ask before it drops them?
- Q4 (F5): When a push starts a round that cannot run, should the session stay at `done` so that you can still post the last comment?
- Q5 (F7): Does the wait reach the server when Claude Code's sandbox is on? Nobody tested it there.
- Q6: When the server cannot reach GitHub, such as after an expired `gh` login, `/api/watch` still replies 200 with the old head. The wait then runs on with no message. Is that acceptable?
- Q7: What should happen when you press `r` in Jam Board while the waiting session already runs the round? `r` starts a new `claude /jam:review` (app/tui/src/actions.rs:29). It would find stage `verify` and resume it, so two sessions could write rounds of the same review. Nobody reproduced this.
- Q8: A force-push that only removes commits starts no round, because the reviewed commit already holds the new head. Is that what you want? The requirements reviewer set this aside: the request asks for new commits only.
- Q9: The magenta mark hides the orange mark, so you do not see new PR activity until you post the comment. Is that what you want? The requirements reviewer set this aside: the README documents it.
- Q10: A push takes up to about 5 minutes to start a round. Is that fast enough? The requirements reviewer set this aside: the server's poll interval predates the change, and the README documents the delay.
- Q11: The Codex, Gemini and Antigravity assistants do not wait. Is that the intended scope? The requirements reviewer set this aside: the request names a Claude Code session.
- Q12: A failed `list_files` call can clear the magenta mark until the next scan, 5 seconds later. Is that acceptable? The requirements reviewer set this aside.
