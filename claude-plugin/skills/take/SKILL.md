---
name: take
disable-model-invocation: true
description: Run one session through the Jam Factory — spec, plan, implement, verify and triage — tracked in files that the jam-factory MCP server keeps. Run it on a feature branch, in the main checkout or in a worktree. Pass a description or a GitHub issue to start the branch's session. Pass nothing to start it from the conversation. Resume an unfinished session with /jam:resume. It runs on its own and asks only when the request is unclear. Add -a/--autonomously to never ask, or -i/--interactive to approve every step. Never merges or pushes.
argument-hint: "[-a|--autonomously | -i|--interactive] [description | issue number or URL]"
allowed-tools: Bash(echo *), Bash(git rev-parse *), Bash(git branch --show-current), Bash(git log *), Bash(gh pr view *), Bash(date *), Bash(*/scripts/draft.sh *), mcp__plugin_jam_jam-factory
---

Run my current session through the factory.

What I gave you: $ARGUMENTS

Worktree: !`git rev-parse --show-toplevel`

Current branch: !`git branch --show-current`

HEAD: !`git rev-parse --short HEAD`

Read `${CLAUDE_PLUGIN_ROOT}/skills/take/state.md` before you start. It holds the tools and the format of every file this skill writes.

## Where things are

- **Worktree**: the value above. It is the main checkout or a linked worktree.
- **Git repositories**: the worktree, plus each folder below it that holds a `.git` entry. A project can hold subprojects with their own git repositories. Every `git status`, restore and commit in this skill runs in each git repository.
- **Branch**: the last segment of the current branch. For `octonato/rate-limit`, it is `rate-limit`.
- **Repo**: the name of the worktree's parent folder.
- **Org**: the name of the folder above the repo folder. For the worktree `~/Sources/octonato/jam-factory/rate-limit`, the org is `octonato` and the repo is `jam-factory`.
- **Session id**: the id of the branch's live session, such as `session-20261104-0912-3f00486`. **Pick the command** finds it, or `start_session` returns it.
- **Session**: the session named by `org`, `repo`, `branch` and `session id`. The tools of the `jam-factory` MCP server read and write its files, as `state.md` says. Every file path in this skill, such as `spec.md` or `round-{round}/report.md`, is relative to the session.

If the `jam-factory` tools are missing, tell me to run `just install` in the `app/` folder of the jam-factory repository. Then stop.

After this skill creates `session.json`, each change to it, such as "set `stage: plan`", is an `update_session` call.

## Modes

The session's `mode` in `session.json` sets when the factory asks me something:

| Mode | Spec | Plan | Extra reviewers | Triage |
|---|---|---|---|---|
| `default` | only when the request is unclear | never | never | never |
| `autonomous` | never | never | never | never |
| `interactive` | always | always | always | always |

I may edit `mode` by hand at any time. Re-read `session.json` before each stage and before each step that may ask me something. Follow the mode it holds at that moment.

## Journal

A journal call is a call to `journal_agent` or `journal_dev`, as `state.md` describes them. Each step that makes a journal call names its fields. Every journal call follows these rules:

- A journal call that fails never stops the skill. Tell me the error in one line and go on.
- `title` is a short title for the session, under 60 characters.
- `request` is the request in one or two sentences.
- `links` holds the full GitHub URLs of the issue the session started from and of the branch's PR, when you know them.
- When we discuss something that no journal call covers, you may add `discussion` bullets for it at the next journal call.

## Pick the command

If the current branch is empty, HEAD is detached. Tell me to switch to a feature branch and stop.

Take the flags out of what I gave you:

- `-a` or `--autonomously`: the mode is `autonomous`.
- `-i` or `--interactive`: the mode is `interactive`.

If I passed both mode flags, tell me they conflict and stop. The rest is the argument. If I passed `-f` or `--feedback` as a flag, tell me that `/jam:feedback` imports PR feedback now, and stop. A flag is a whole word, not part of a description: "fix the -f flag" is a description. Reject these before changing any file or mode.

Find the session. Call `list_sessions` with `org`, `repo`, `branch` and `category: session`. When it lists a session, use its `session` value as the session id. The session holds `session.json`. List its files with `list_files`. When it lists none, the session holds no `session.json`.

- **The session holds `session.json` with `finalized: true`**: tell me the session is finalized and stop.
- **The session holds `session.json` and a pending feedback checkpoint** (`feedbackImport` is not null, or `list_files` lists `feedback-pending.md` or `round-{round + 1}/reviews/github-feedback.md`): tell me to run `/jam:resume` and stop. This check runs before the existing-session refusal.
- **The session holds `session.json`**: tell me the branch already has the live session `{session id}`. Tell me to run `/jam:resume` to resume it, or to run `/jam:finalize-session` to finish it before you start a new one. Stop.
- **Anything else**: go to **New session**.

## Usage

Show this list when a step says to show the usage:

- `/jam:take <description | issue>`: start the branch's session from a description or a GitHub issue.
- `/jam:take`: start the branch's session from what we discussed in this conversation.
- `-a` or `-i` on any call: set the session's mode to `autonomous` or `interactive`.

## New session

1. Find the base, the branch the session merges into. Take the first that works:
   1. The `parent` in the worktree's `.jam-factory/stack.json`, when the file exists and `git rev-parse --verify --quiet refs/heads/{parent}` finds the branch.
   2. The remote's default branch: `git symbolic-ref --short refs/remotes/{remote}/HEAD`, with the remote prefix dropped. The remote is `upstream` when `git remote` lists it, otherwise `origin`.
   3. `main`, when `git rev-parse --verify --quiet main` finds it.
2. If none works, ask me for the base. Otherwise tell me the base in one line, and don't ask.
3. If the current branch is the base, tell me to create a feature branch and run the skill there. Stop. The factory never creates branches.
4. If the argument is empty and we have not discussed what to build in this conversation, show the usage and stop.
5. Read the request:
   - **An empty argument**: the request is what we discussed in this conversation. Write the goal, the decisions we made and the constraints. A reader who never saw the conversation must be able to act on it.
   - **An issue number, `#n` or an issue URL**: run `gh issue view {issue} --json number,title,body,url`. The request is the issue's title, URL and body.
   - **Anything else**: the request is the argument, verbatim.
6. Call `start_session` with `category: session` and HEAD as `head`, as `state.md` says. Pass `fields` with this worktree, the repo, the current branch and the base. Set `mode` from the flag, or `default` without one. Set `flow: build`, `stage: spec`, `round: 0`, `lastRound: false`, every count `0` and `blocked: null`. If the call fails with `exists`, tell me its message and stop. Use the returned `session` as the session id.
7. Create `request.md` with `write_file`, holding the request, as `state.md` shows.
8. Call `journal_agent` with `title`, `request` and `links`, as **Journal** says.
9. Append a `request` line to `runs.jsonl` with `append_file` and `agent: "main"`. Set its `started` and `ended` to the current time. Set `durationMs: null`.
10. Go to **Spec**.

## Spec

Take the `started` time for `runs.jsonl`.

If `list_files` lists `spec.md`:

- **`autonomous`**: accept it.
- **`default` or `interactive`**: show me its name, `factory:{org}/{repo}/{branch}/{session id}/spec.md`, and ask me to approve it or ask for changes. Apply the changes with `edit_file` until I approve.

Otherwise pick how to write it:

- **`interactive`**: brainstorm it with me.
- **`autonomous`**: write it alone.
- **`default`**: judge whether the request is clear. A request is clear when it has one reading, a bounded scope and a checkable result. If it is clear, write it alone. Otherwise brainstorm it with me. Tell me your judgement in one line.

To brainstorm it with me:

1. Read the request in `request.md` with `read_file`. Read the code it touches until you can explain how it works today and what the change would touch.
2. Play the request back in your own words, in about 200 words. Add what you found in the code that bears on it, such as a constraint, a conflict or a cheaper path. If you can't tell why I want it, say what you think it is for, in a line that starts with "I think".
3. Ask me questions, one at a time. Ask only when the answer changes what gets built and neither the request nor the code answers it. Otherwise state your call and your reason, and move on. Never ask what I already decided.
4. Lay out the approaches in a message of their own: the two or three that fit, what each trades off, and the one you recommend. Ask me to pick one. When only one approach fits, say why the others don't, and go on.
5. Write `spec.md` with `write_file`. Cover the goal and why I want it, the goals and non-goals, the constraints, the approaches with the one I picked and why, and the decisions we made. List each choice you made alone under **Assumptions**.
6. Show me the spec as `factory:{org}/{repo}/{branch}/{session id}/spec.md`, and ask me to approve it or ask for changes. Apply the changes with `edit_file` until I approve.

While brainstorming, write no code and commit nothing.

When I approve a brainstormed spec, call `journal_agent` with `discussion`, as **Journal** says. Pass one bullet per decision we made, with its reason, and at most 8 bullets.

To write it alone, read the request and the code it touches. Ask me nothing. Save `spec.md` with `write_file`, sized to the task. A small, obvious task gets a short spec: the problem, the change and how to check it. List each choice the request left open under **Assumptions**. Never commit the spec.

Once the spec is approved, accepted or written, append a `spec` line to `runs.jsonl` with `append_file` and `agent: "main"`. Set `stage: plan` and go to **Plan**.

## Plan

Take the `started` time for `runs.jsonl`.

If `list_files` lists `plan.md`:

- **`interactive`**: show me its name, `factory:{org}/{repo}/{branch}/{session id}/plan.md`, and ask me to approve it or ask for changes. Apply the changes with `edit_file` until I approve.
- **`default` or `autonomous`**: accept it.

Otherwise read `spec.md` with `read_file`, and judge its size. A spec is small when one implementer can make the whole change and test it in one go.

For a small spec, write `plan.md` alone with `write_file`. It holds one task, `### Task 1: {title}`. The task names the files to change, the change, and the tests that prove it.

For a larger spec, load `superpowers:writing-plans` with the **Skill** tool, and follow it with these overrides:

- The spec is `spec.md`.
- Save the plan as `plan.md` with `write_file`, and change it with `edit_file`. Never write under `docs/superpowers/`.
- Leave out the header line that names a sub-skill for agentic workers.
- Leave out the commit steps. The factory commits each task.
- Never commit the plan.
- Skip its execution handoff.

In `interactive` mode, show me the plan as `factory:{org}/{repo}/{branch}/{session id}/plan.md`, and ask me to approve it or ask for changes. Apply the changes with `edit_file` until I approve. In the other modes, ask me nothing and accept the plan.

When I approve the plan or you accept it, create `tasks.md` with `write_file`. Add one `open` task per `### Task N` heading in the plan, in order. Give each task the heading's title and the source `plan task N`. Set its text to the task's full text. Append a `plan` line to `runs.jsonl` with `append_file` and `agent: "main"`. Set `tasksOpen`, set `stage: implement`, and go to **Implement**.

## Implement

Run `git status --porcelain`. If it prints anything:

- **`/jam:resume` sent you here, and `tasks.md` holds a task that is not `done`**: the changes are the interrupted work of the first such task. Tell me so in one line, and go on.
- **Anything else**: set `stage: blocked` and `blocked: { "stage": "implement", "reason": "dirty worktree" }`. List the files and stop.

Read `tasks.md` with `read_file`. Set every `failed` task back to `open` with `edit_file`. Then take each `open` task in order. For each one:

### 1. Implement

Take the `started` time for `runs.jsonl`. Run the `jam:implementer` agent with the **Agent** tool. Pass it only:

- the worktree
- the session's `org`, `repo`, `branch` and `session`
- the task's ID, title and text
- for the task with interrupted work, a note that the worktree holds the interrupted run's uncommitted changes. The implementer starts from them, checks them against the task, finishes what is missing and keeps what is right.

When the task's source starts with `round` or `deferred`, set `effort: "high"`. Otherwise set no effort.

Pass nothing else from this conversation. Read the last line of its reply.

Append an `implement` line to `runs.jsonl` with `append_file`, `agent: "jam:implementer"`, `round` set to the open round, the task's ID as `task`, and `outcome: "done"` on `READY` or `outcome: "failed"` on `FAILED`.

### 2. On `FAILED`

1. In each repository, restore the tracked files with `git restore --staged --worktree .`.
2. In each repository, delete only the untracked files the task created, as `git status --porcelain` lists them.
3. Set the task to `status: failed` in `tasks.md` with `edit_file`.
4. Set `stage: blocked` and `blocked: { "stage": "implement", "reason": "<the agent's reason>" }`. Stop.

### 3. On `READY`

Commit as section **4. Commit** of `${CLAUDE_PLUGIN_ROOT}/commands/autonomously.md` says. The task is the phase. The session is the task that section names:

- In a build session, the session's first commit in each repository describes the whole session. Take its subject and body from `spec.md`. In a vibe session, each commit describes its own fix.
- For a fix task, the body names the finding it fixes. Its type is `fix` only when the finding is a real bug, as that section says.

If the commit fails, set `stage: blocked` and `blocked: { "stage": "implement", "reason": "<git's error>" }`. Leave the changes in place. Stop.

With `edit_file`, record each commit in the task's `commit` field, as `state.md` shows, and set the task to `status: done`. Update `tasksOpen` and `tasksDone`.

### When no task is open

If `lastRound` is `true`, set `stage: done` and go to **Done**. Otherwise set `stage: verify` and go to **Verify**.

## Verify

If `list_files` lists `round-{round}/report.md` and not `round-{round}/triage.md`, the round's review is done. Skip to step 7.

1. Run `git status --porcelain`. If it prints anything, list the files, set `stage: blocked` and `blocked: { "stage": "verify", "reason": "dirty worktree" }`, then stop.
2. Add one to `round`. The run directory is `factory:{org}/{repo}/{branch}/{session id}/round-{round}/`.
3. The target is the range `{merge base}..HEAD`, where the merge base is `git merge-base {base} HEAD`. If the base branch is not local, use `{remote}/{base}`.
4. Read `spec.md` with `read_file`. In a vibe session, read `request.md` instead. Write a problem statement from it, as Step 2 of `${CLAUDE_PLUGIN_ROOT}/skills/independent-reviewer/SKILL.md` describes. Keep only the problem and the intended behaviour. Cut the design.
5. Read `${CLAUDE_PLUGIN_ROOT}/skills/review/review.md` and follow its steps 1 to 3. Use the target, the run directory and the problem statement. Take the `started` time for `runs.jsonl` before each dispatch. When a reviewer returns, append a `review` line with `append_file`, the reviewer's name as `agent` and `file` set to its review file, such as `round-{round}/reviews/independent-review.md`. When `jam:report-writer` returns, append a `report` line.
6. If `list_files` does not list `round-{round}/report.md`, set `stage: blocked` and `blocked: { "stage": "verify", "reason": "no report" }`. Lower `round` by one. Stop.
7. Follow step 4 of `review.md`, **Extra reviewers**, with the same target and run directory. `round-{round}/extras.md` holds the decision. Before you follow it, re-read `mode`. If it is not `interactive` and the decision is `pending`, set `decision: none`. Append the `review` and `report` lines of the agents it runs, as in step 5.
8. Set `stage: triage` and go to **Triage**.

## Triage

Re-read `mode`. If `feedbackImport` is not null, read `${CLAUDE_PLUGIN_ROOT}/skills/take/feedback.md` and follow **Triage imported feedback**. Use the fresh `started` timestamp it returns for this invocation. Otherwise take the `started` time for `runs.jsonl`, read `${CLAUDE_PLUGIN_ROOT}/skills/take/triage.md` and follow it, with the session, the current round and the mode.

Take `ended` after triage returns, then update the counts. `mustFix`, `shouldFix` and `nit` count the findings left after triage step 2, by severity. For a feedback import, **Triage imported feedback** in `feedback.md` replaces the ordinary triage call. On resume, it reconciles existing decisions before processing the rest. Clear `feedbackImport` in the same `update_session` call that applies the outcome below. Append exactly one `triage` line to `runs.jsonl` with `append_file` and `agent: "main"`. Use this invocation's `started` and `ended`. This is the single append path, including direct import resumes. Then branch on the outcome:

- `next round`: set `stage: implement` and go to **Implement**.
- `last round`: set `lastRound: true` and `stage: implement`. Go to **Implement**.
- `finalize`: set `stage: done` and go to **Done**.

## Done

1. When the session's `flow` is `review`, go to step 5.
2. Run `gh pr view --json state,url` on the current branch. When it reports a PR in any state, keep its `url` and go to step 5. When `gh` fails or finds no PR, go on.
3. Call `repo_config` with `org` and `repo`. A `not_found` error means the repo has no `repos` entry, and `prEnabled` is absent. On any other error, tell me the error in one line and go to step 5.
4. When `prEnabled` is `true` or absent:
   1. Draft the title and the description, as **PR draft** says.
   2. Save them to the session's `pr.md`, as `state.md` shows. When `list_files` does not list `pr.md`, create it with `write_file`. Otherwise read it with `read_file`, and replace it with `write_file` and its version as `expected_version`. When the write fails, tell me the error in one line and go on.
   3. Write the same title and description to the draft file and build the PR link, as **PR draft** says. Do this even when the session write failed.
5. Show me:
   - the commits, one line each, from `tasks.md`: short hash and subject
   - the tasks still `open` or `failed`
   - the deferred findings without an issue, from `deferred.md`
   - the session, as `factory:{org}/{repo}/{branch}/{session id}/`
   - when step 2 found a PR: its URL, in one line
   - when step 4 drafted the PR: the PR title, the description, the path of the draft file and the PR link

Ask me nothing about the draft. If any deferred finding has no issue, tell me that `/jam:gh-issue-create` opens one. Tell me to run `/jam:review` to review the branch again, or `/jam:review --fix` to review it and fix the findings. Tell me that `/jam:finalize-session` walks the deferred entries, finalizes the session and finishes the branch.

### PR draft

Draft a title and a description:

- Read the repo's commit style from `git log --format=%s -20 {base}`. If the base branch is not local, use `{remote}/{base}`. The title follows that style, on one line.
- The description is short. It holds what helps a reviewer: what the change does, the design decisions and assumptions from `spec.md`, or from `request.md` when the session holds no `spec.md`, and the deferred entries left, with their issues, from `deferred.md`. For each deferred entry with a `- reason:` line, the description gives that reason.

Write the draft file and build the PR link. `draft.sh` stands for `${CLAUDE_PLUGIN_ROOT}/scripts/draft.sh`.

1. Run `draft.sh dir` in the worktree. It prints the path of the drafts folder.
2. Write the draft to `pr.md` in that folder. When the file exists, read it first, then replace it. The first line is the title, and the description follows a blank line:

   ```markdown
   # {title}

   {description}
   ```

3. Run `draft.sh pr {github} {base} {branch} "{file}"`. It prints the PR link, which opens GitHub's new-PR form, filled with the draft.
   - `{github}`: the `github` that `repo_config` returned, or `{org}/{repo}` without one.
   - `{base}`: the session's `base`.
   - `{branch}`: the full name of the current branch, such as `octonato/rate-limit`.
   - `{file}`: the path of the draft file.
4. When the script printed `body left out`, tell me to paste the body from the file.

When the script fails, tell me its message in one line and go on. Build the link only with `draft.sh`. Never encode a link by hand.

## Rules

- You never merge, push or open a PR.
- Read and write the session's files only with the `jam-factory` tools, as `state.md` says.
- Load a skill with the **Skill** tool only where a step of this skill names it.
- Update `session.json` with `update_session` on every stage change.
- Append a line to `runs.jsonl` with `append_file`, as `state.md` defines it: one per agent run, and one per main-conversation stage. For an agent run, take `tokens`, `toolUses` and `durationMs` from the `totalTokens`, `toolUses` and `durationMs` the **Agent** tool reports when the agent finishes.
- Make every journal call as **Journal** says.
- Ask me only where the session's mode allows it. A blocked session is the one exception.
- Keep me posted with one short line per stage change. For example: `feature-1: round 2 verify done, 1 must-fix, 2 should-fix → triage`.
