---
name: review
disable-model-invocation: true
description: Review the current branch as a factory round that Jam Board shows. When the branch has a done build or vibe session, the round goes into that session and stops before triage. Otherwise it reviews the branch's open PR, or the PR you name, as a review session. The first round of a review session reviews the whole PR. A later round reviews the commits since the last round, or the whole PR after a rebase. Add --full to review the whole PR on a later round of a review session. Pass a commit hash to review from that commit. A review session writes the PR comment to round-N/submit.md and drops the findings already on the PR. It never posts the comment. After a round of a coworker's PR, the open session waits for new commits on the PR, and a push starts the next round. A later round asks the PR author about the last posted round's findings that are neither addressed nor answered. Add --fix to triage the findings and commit their fixes, on any branch. With --fix and no PR argument, a branch with no live session gets a vibe session for the round instead. Add -a/--autonomously to never ask, or -i/--interactive to pick extra reviewers.
argument-hint: "[-a|--autonomously | -i|--interactive] [--fix] [--full] [PR number or URL | commit hash]"
allowed-tools: Bash(echo *), Bash(git rev-parse *), Bash(git branch --show-current), Bash(date *), Bash(*/skills/review/fetch-comments.sh *), Bash(*/skills/review/wait-for-push.sh *), mcp__plugin_jam_jam-factory
---

Review the current branch as a factory round. Change no code, unless I pass `--fix`.

What I gave you: $ARGUMENTS

Worktree: !`git rev-parse --show-toplevel`

Current branch: !`git branch --show-current`

HEAD: !`git rev-parse --short HEAD`

Read `${CLAUDE_PLUGIN_ROOT}/skills/take/state.md` before you start. It holds the tools and the format of every file this skill writes.

## Where things are

- **Worktree**: the value above. It is the main checkout or a linked worktree.
- **Branch**: the last segment of the current branch. For `octonato/rate-limit`, it is `rate-limit`.
- **Repo**: the name of the worktree's parent folder.
- **Org**: the name of the folder above the repo folder. For the worktree `~/Sources/octonato/jam-factory/rate-limit`, the org is `octonato` and the repo is `jam-factory`.
- **Session id**: the id of the branch's live build or vibe session, or of its live review, such as `review-pr42-20261115-1152-e5a2575`. **Session round** or **Routing** finds it, or `start_session` or **No session** returns it.
- **Session**: the session named by `org`, `repo`, `branch` and `session id`. The tools of the `jam-factory` MCP server read and write its files, as `state.md` says. Every file path in this skill, such as `round-{round}/report.md`, is relative to the session.

If the `jam-factory` tools are missing, tell me to run `just install` in the `app/` folder of the jam-factory repository. Then stop.

After this skill creates `session.json`, each change to it, such as "set `stage: submit`", is an `update_session` call.

## Modes

The session's `mode` in `session.json` sets when the review session asks me something:

| Mode | Extra reviewers |
|---|---|
| `default` | never |
| `autonomous` | never |
| `interactive` | always |

I may edit `mode` by hand at any time. Re-read `session.json` before each stage and before each step that may ask me something. Follow the mode it holds at that moment.

## Arguments

Take the flags out of what I gave you:

- `-a` or `--autonomously`: the mode is `autonomous`.
- `-i` or `--interactive`: the mode is `interactive`.
- `--fix`: after the review, triage the findings and commit their fixes.
- `--full`: a later round of a review session reviews the whole PR.

If I passed both mode flags, tell me they conflict and stop. The rest is the argument. It is one of:

- **Nothing**: the PR is the current branch's PR.
- **A PR number or URL**: the PR is that number or URL. A PR URL holds `/pull/`. `#n` and a number of up to 6 digits are PR numbers.
- **A commit hash**: 7 to 40 hex characters. The PR is the current branch's PR. The hash is inclusive: the round reviews `{hash}^..HEAD`.
- **Anything else**, such as a range, a description or another flag: tell me that `/jam:review` takes a PR number or URL, or a commit hash. Stop.

If I passed `--full` and a commit hash, tell me they conflict and stop.

## Session round

Look for the branch's build or vibe session first. If the current branch is empty, go to **Checks**. Otherwise call `list_sessions` with `org`, `repo`, `branch` and `category: session`. When it lists a session, use its `session` value as the session id, and read its `session.json` with `read_file`. When it lists none, or the session holds `finalized: true`, go to **No session**.

1. If I passed `--full`, tell me that `--full` applies only to review sessions and stop.
2. If I passed a PR number or URL, tell me the branch has the live session `{session id}`, and that `/jam:review` reviews it with no PR argument. Stop.
3. If I passed `--fix`, `stage` is `triage` and `feedbackImport` is null, the last round waits for its fixes. If I passed a mode flag, set `mode` to it. Go to step 8.
4. If `stage` is not `done`, or `feedbackImport` is not null, tell me to finish the session with `/jam:resume` first. Stop.
5. With a commit hash, check that it is a commit of the branch. `{base}` is the `base` of `session.json`, or `{remote}/{base}` when the base is not local. The hash is a commit of the branch when `git merge-base --is-ancestor {hash} HEAD` succeeds and `git merge-base --is-ancestor {hash} {base}` fails. Otherwise tell me `{hash}` is not a commit of the branch and stop.
6. If I passed a mode flag, set `mode` to it. Set `lastRound: false` and `stage: verify`. Tell me the session id, the mode and the round this run adds in one line.
7. Read `${CLAUDE_PLUGIN_ROOT}/skills/take/SKILL.md`. Use its **Where things are** and **Rules** sections. Follow its **Verify** section, with two changes:
   - With a commit hash, the target of step 3 is `{hash}^..HEAD`.
   - Step 8 sets `stage: triage`. With `--fix`, go to step 8. Otherwise go to step 9.
8. With `--fix`, follow the **Triage**, **Implement** and **Done** sections of `${CLAUDE_PLUGIN_ROOT}/skills/take/SKILL.md`. Stop there.
9. Show me:
   - `factory:{org}/{repo}/{branch}/{session id}/round-{round}/report.md`
   - the reviewers that ran
   - the number of `must-fix`, `should-fix` and `nit` findings

   Tell me that `/jam:review --fix` triages and fixes the findings. Do not repeat the findings. Stop here: the rest of this skill is for review sessions.

## No session

The branch holds no live build or vibe session.

1. If I passed a PR number or URL, or did not pass `--fix`, go to **Checks**. It reviews the PR as a review session.
2. Call `list_sessions` with `org`, `repo`, `branch` and `category: review`. If it lists a live review, go to **Checks**. It resumes that review.
3. Find the branch's PR with `gh pr view --json number,title,body,url,baseRefName,state`. The branch has a PR when the command succeeds and `state` is `OPEN`.
4. Read `${CLAUDE_PLUGIN_ROOT}/skills/take/vibe.md` and follow **Start from the branch**. Pass it the mode flag, the PR and the commit hash, each when it exists. It also opens the session's journal block.
5. Go to **Session round** step 6, with the session it started.

## Checks

Run these checks before you change any session file:

1. If the current branch is empty, HEAD is detached. Tell me to check out the PR's branch with `gh pr checkout` and stop.
2. Without a PR number or URL, run `gh pr view --json number` to find the current branch's PR. If the branch has no PR, tell me it has no live session and no PR. Tell me to open a PR, or to run `/jam:review --fix` to review and fix the branch in a vibe session. Stop.
3. Run `gh pr view {pr} --json number,title,body,url,headRefName,headRefOid,baseRefName,state`. If `state` is not `OPEN`, tell me the PR is `{state}` and stop. From here on, `{pr}` is its `number`.
4. With a PR number or URL, run `gh pr view --json number` on the current branch. If the branch has no PR, or its `number` is not `{pr}`, tell me to run `gh pr checkout {pr}` and stop. Do not compare branch names: `gh pr checkout` may name the local branch differently from `headRefName`. The factory never checks out or creates a branch.
5. With a commit hash, check that it is a commit of the PR. The remote is `upstream` when `git remote` lists it, otherwise `origin`. Run `git fetch {remote} {base}`, with `{base}` the PR's `baseRefName`. The hash is a commit of the PR when `git merge-base --is-ancestor {hash} HEAD` succeeds and `git merge-base --is-ancestor {hash} {remote}/{base}` fails. Otherwise tell me `{hash}` is not a commit of the PR and stop. If `git rev-parse HEAD` differs from the PR's `headRefOid`, also tell me that HEAD is not the PR head, and that refreshing the branch on Jam Board (`R` on the worktree's row) brings in the PR's new commits.

## Routing

Call `list_sessions` with `org`, `repo`, `branch` and `category: review`. When it lists a session, it is the branch's live review. Use its `session` value as the session id, and read its `session.json` with `read_file`.

Before you route, stop on these cases:

- **The live review's `pr` is not `{pr}`**: tell me the branch already has the live review `{session id}` for another PR. A branch holds one review. Tell me to review that PR from its own worktree. Stop.
- **I passed a commit hash, and the live review's round is unfinished**: tell me to run `/jam:review` without an argument to finish that round first. Stop. The round is unfinished at stage `verify`, `submit` or `blocked`, unless the last run stopped before its round started. That is the case when `list_files` lists no file under `round-{round + 1}/`, and one of these holds:
  - `stage` is `verify` and `round` is `0`.
  - `stage` is `blocked` and `blocked.stage` is `verify`.

If I passed a mode flag and there is a live review, set `mode` to it.

Then route:

| Live review | Action |
|---|---|
| none | go to **New session** |
| stage `verify` | resume it: go to **Verify** |
| stage `submit` | resume it: go to **Fix** with `--fix`, or to **Submit** without it |
| stage `triage` or `implement` | resume it: go to **Fix** |
| stage `blocked` | resume it: go to **Blocked** |
| stage `done` | start a new round: go to **Verify** step 1 |

When you resume or start a new round, tell me the session id, the mode, the stage and the round in one line before you go on.

## New session

1. Call `start_session` with `category: review`, HEAD as `head` and `{pr}` as `pr`, as `state.md` says. Pass `fields` with this worktree, the repo and the full name of the current branch. Set `flow: review`, `pr` to `{pr}` and `base` to the PR's `baseRefName`. Set `mode` from the flag, or `default` without one. Set `stage: verify`, `round: 0`, `lastRound: false`, every count `0` and `blocked: null`. If the call fails with `exists`, tell me its message and stop. Use the returned `session` as the session id.
2. Create `request.md` with `write_file`, as `state.md` shows. The `source` is the PR's `url`. The body holds the PR's title and body.
3. Call `journal_agent` with the `title` `Review of {owner/name} PR {pr}`, a `request` from the PR's title, and the PR's `url` in `links`, as **Journal** in `${CLAUDE_PLUGIN_ROOT}/skills/take/SKILL.md` says. `{owner/name}` is the PR's repository, from its `url`.
4. Append a `request` line to `runs.jsonl` with `append_file` and `agent: "main"`. Set its `started` and `ended` to the current time. Set `durationMs: null`.
5. Go to **Verify** step 1.

## Verify

If this session still runs a wait, stop its background task first. **Wait** starts it.

On a resume at stage `verify`, read `round-{round}/report.md` with `read_file`. If it holds an entry under **Findings** and `list_files` does not list `round-{round}/submit.md`, the round's review is done. Skip to step 9.

When a `pushed {sha}` line of **Wait** started the round and step 1 or 2 stops it, do not set `stage: blocked`. Leave `stage: done` and `blocked: null`. Tell me why the round did not start, and that `/jam:review` runs it once the cause is fixed. When the PR is merged or closed, tell me that instead, and name no next round.

1. Run `git status --porcelain`. If it prints anything, list the files, set `stage: blocked` and `blocked: { "stage": "verify", "reason": "dirty worktree" }`, then stop.
2. Sync with the PR. Run `gh pr view {pr} --json headRefOid,state`.
   - If `state` is not `OPEN`, set `stage: blocked` and `blocked: { "stage": "verify", "reason": "PR is {state}" }`. Stop.
   - If `git rev-parse HEAD` differs from `headRefOid`, move the branch to the PR head:
     1. Run `git fetch {remote} refs/pull/{pr}/head`. The remote is `upstream` when `git remote` lists it, otherwise `origin`.
     2. If `git merge-base --is-ancestor HEAD {headRefOid}` succeeds, run `git merge --ff-only {headRefOid}`.
     3. Otherwise, if HEAD is the `syncedHead` of `session.json`, the author rewrote the branch and I have no commits of my own. Run `git reset --keep {headRefOid}`. Tell me the old and the new HEAD in one line.
     4. Otherwise, if `session.json` has no `syncedHead`, set `stage: blocked` and `blocked: { "stage": "verify", "reason": "HEAD is not on the PR, and the session does not record the last PR head it synced to: check the branch for commits of your own, then refresh it on Jam Board" }`. Stop.
     5. Otherwise, set `stage: blocked` and `blocked: { "stage": "verify", "reason": "the branch has commits that are not on the PR: refresh it on Jam Board" }`. Stop.
   - If the fetch, the merge or the reset fails, set `stage: blocked` and `blocked: { "stage": "verify", "reason": "<git's error>" }`. Stop.
   - HEAD is now the PR head. Set `syncedHead` to `headRefOid` with `update_session`, also when the branch did not move.
3. Pick the scope:
   - **A commit hash**: the scope is the range `{hash}^..HEAD`. **Checks** step 5 already checked that the hash is a commit of the PR. When step 2 reset the branch, run `git merge-base --is-ancestor {hash} HEAD`. If it fails, tell me `{hash}` is no longer a commit of the PR and stop.
   - **No commit hash, and `round` is `0`**: the scope is the whole PR. `--full` changes nothing.
   - **No commit hash, and `round` is above `0`**: with `--full`, the scope is the whole PR. Tell me in one line that `--full` asked for it. Without `--full`, the scope is the range `{reviewedHead}..HEAD` when `reviewedHead` is set, `git merge-base --is-ancestor {reviewedHead} HEAD` succeeds and `git rev-list --merges {reviewedHead}..HEAD` prints nothing. Otherwise the scope is the whole PR. Tell me why in one line: the session has no recorded head, the branch was rebased, or the branch has a merge since the last round. A merge, such as GitHub's **Update branch**, brings the base branch's changes into the range.
4. Check the scope's diff. For a range, run `git diff --shortstat {range}`. For the whole PR, run `gh pr diff {pr} --name-only`. If it prints nothing, tell me there is nothing new to review. `round` stays as it is. When `round` is `0`, stop. Otherwise go to **Wait**.
5. Add one to `round` and set `stage: verify`. The run directory is `factory:{org}/{repo}/{branch}/{session id}/round-{round}/`.
6. The target is the PR number for the whole PR, or the range. Write a problem statement from the linked issue and the PR's title and body, as Step 2 of `${CLAUDE_PLUGIN_ROOT}/skills/independent-reviewer/SKILL.md` describes. The problem statement comes from the PR for a range too.
7. Read `${CLAUDE_PLUGIN_ROOT}/skills/review/review.md` and follow its steps 1 to 3. Use the target, the run directory and the problem statement. Tell it that the caller already checked the PR checkout in **Checks**. Its step 1 then skips that check. Give the reviewers no findings from earlier rounds. Take the `started` time for `runs.jsonl` before each dispatch. When a reviewer returns, append a `review` line with `append_file`, the reviewer's name as `agent` and `file` set to its review file, such as `round-{round}/reviews/independent-review.md`. When `jam:report-writer` returns, append a `report` line.
8. If `list_files` does not list `round-{round}/report.md`, set `stage: blocked` and `blocked: { "stage": "verify", "reason": "no report" }`. Lower `round` by one. Stop.
9. Follow step 4 of `review.md`, **Extra reviewers**, with the target and the same run directory. When you skipped to this step, take the target from the `target` field of `report.md`. `round-{round}/extras.md` holds the decision. Before you follow it, re-read `mode`. If it is not `interactive` and the decision is `pending`, set `decision: none`. Append the `review` and `report` lines of the agents it runs, as in step 7.
10. In one `update_session` call, set `mustFix`, `shouldFix` and `nit` from the findings in `report.md`, by severity. Set `reviewedHead` to the full sha that `git rev-parse HEAD` prints. With `--fix`, go to **Fix**. Otherwise set `stage: submit` and go to **Submit**.

## Submit

Take the `started` time for `runs.jsonl`. The run directory is `factory:{org}/{repo}/{branch}/{session id}/round-{round}/`.

1. Read `${CLAUDE_PLUGIN_ROOT}/skills/review/submit.md` and follow it. Pass it the run directory, and the `pr` of `session.json` as its `{pr}`. Step 4 of `submit.md` uses that PR number, for a range too.
2. When `round-{round}/submit.md` holds no question and no finding, or does not exist, the session still goes to `done`. If `submit.md` stops on an error, append a `comment` line to `runs.jsonl` with `append_file`, `agent: "main"` and `outcome: "blocked"`. Set `stage: blocked` and `blocked: { "stage": "submit", "reason": "<the error>" }`. Stop.
3. Append a `comment` line to `runs.jsonl` with `append_file`, `agent: "main"` and `outcome: "done"` on every successful Submit, including when the round has nothing to post and no `submit.md` was written. The dashboard treats this line as the round's completion signal. It also accepts an existing `submit.md`.
4. Set `stage: done`.
5. Write the round to the journal, as **Journal** in `${CLAUDE_PLUGIN_ROOT}/skills/take/SKILL.md` says. `{count}` is the number of entries under **Findings** in `round-{round}/report.md`. `{owner/name}` is the PR's repository, from the PR URL in `request.md`.
   1. Call `journal_agent` with the `discussion` bullet `Round {round}: {count} findings`, or `Round {round}: no findings` when `{count}` is `0`.
   2. Call `journal_dev` with the summary `Reviewed {owner/name}#{pr}, {count} findings`, or `Reviewed {owner/name}#{pr}, no findings` when `{count}` is `0`. Pass the PR URL in `links` and `{round}` in `round`.
6. Go to **Done**.

## Done

Show me:

- the PR URL, from `request.md`
- `factory:{org}/{repo}/{branch}/{session id}/round-{round}/submit.md`, the number of questions and the number of findings in it, or that the round has nothing to post
- the session, as `factory:{org}/{repo}/{branch}/{session id}/`

Tell me to post the comment with Submit on Jam Board. Do not remind me to push, merge or open a PR.

Go to **Wait**.

## Wait

The session waits for new commits on the PR. A push starts the next round.

Skip the wait in any of these cases:

- I passed `--fix`.
- I am the PR's author. Compare the login from `gh pr view {pr} --json author` with the output of `gh api user --jq .login`.
- The CLI has no background tasks.
- The worktree is the main checkout. It is when `git rev-parse --path-format=absolute --git-dir --git-common-dir` prints the same path twice. Tell me that Jam Board watches only linked worktrees, and to run `/jam:review` again after a push. Then stop.

When you skip it after **Done** in another case, tell me to run `/jam:review` again after the coworker pushes new commits. Then stop. When you skip it after **Verify** step 4, stop.

Otherwise, start the wait:

1. If this session still runs an older wait, stop its background task. If `stage` is not `done`, set `stage: done`.
2. Run this command with the **Bash** tool, `dangerouslyDisableSandbox: true` and `run_in_background: true`. `{reviewedHead}` is the value in `session.json`:

   ```
   ${CLAUDE_PLUGIN_ROOT}/skills/review/wait-for-push.sh "{worktree}" {pr} {reviewedHead} [ignored sha]
   ```

   Pass the ignored sha only when a `pushed {sha}` line led to **Verify** and step 4 found nothing new. It is that `{sha}`.
3. Tell me in one line that the session waits for new commits on the PR. End the turn. Do not poll the task.

When the task ends, act on the line it printed:

- **`pushed {sha}`**: re-read `session.json`, then take the first case that matches:
  - `stage` is not `done`, or `reviewedHead` is not the one the wait started with: tell me another session took the round. Stop.
  - `git branch --show-current` does not print the `branch` of `session.json`: tell me the worktree is on another branch, and that `/jam:review` on the PR's branch starts the wait again. Stop.
  - Otherwise: tell me in one line that the author pushed. Go to **Verify** step 1. The round uses no commit hash and no `--full` from the first call.
- **`ended`**: run `gh pr view {pr} --json state` once. When `state` is `OPEN`, tell me the board has not seen the reopened PR yet, and to run `/jam:review` again in about 5 minutes. Otherwise tell me the PR is merged or closed. Stop.
- **`unavailable {reason}`**: tell me the reason, and that `/jam:review` starts the wait again. Stop.

## Fix

This section runs when I passed `--fix`, and on a resume at `triage` or `implement`.

If `stage` is not `triage` or `implement`, set `stage: triage`. Read `${CLAUDE_PLUGIN_ROOT}/skills/take/SKILL.md`. Use its **Where things are** and **Rules** sections. Follow its **Triage**, **Implement** and **Done** sections, with three changes:

- In **Implement**, each commit describes its own fix. The rule about the session's first commit does not apply.
- When a section sends you to **Verify**, go to this skill's **Verify** step 1.
- When a section sets `stage: done`, make the journal calls of **Submit** step 5, with `{round}` in `round`, before you go to **Done**.

## Blocked

Show me the `blocked` reason. Ask me whether I fixed the cause. On yes, set `stage` to `blocked.stage` and `blocked` to `null`. Then go to that stage. For `triage` or `implement`, go to **Fix**.

## Rules

- You never check out a branch and never post the comment. You commit only when I pass `--fix`, or on a resume at `triage` or `implement`.
- Read and write the session's files only with the `jam-factory` tools, as `state.md` says.
- Load a skill with the **Skill** tool only where a step of this skill names it.
- Update `session.json` with `update_session` on every stage change.
- Make every journal call as **Journal** in `${CLAUDE_PLUGIN_ROOT}/skills/take/SKILL.md` says.
- Append a line to `runs.jsonl` with `append_file`, as `state.md` defines it: one per agent run, and one per main-conversation stage. For an agent run, take `tokens`, `toolUses` and `durationMs` from the `totalTokens`, `toolUses` and `durationMs` the **Agent** tool reports when the agent finishes.
- Ask me only where the session's mode allows it. A blocked session is the one exception.
- Keep me posted with one short line per stage change. For example: `rate-limit: round 2 verify done, 1 must-fix, 2 should-fix → submit`.
