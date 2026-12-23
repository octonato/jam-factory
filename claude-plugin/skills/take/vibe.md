# Factory vibe session

This procedure runs a vibe session. `skills/just-vibe/SKILL.md` and `skills/take/SKILL.md` route here. The tools and the formats are in `state.md`. Read and write the session's files only with the `jam-factory` tools.

## Modes

The session's `mode` in `session.json` sets when a vibe session asks me something:

| Mode | Clarify |
|---|---|
| `default` | only when the request is unclear |
| `autonomous` | never |
| `interactive` | always |

Re-read `session.json` before each stage and before each step that may ask me something. Follow the mode it holds at that moment.

## New vibe session

`SKILL.md` already checked that the session holds no `session.json`.

1. Find the base, the branch the session merges into. Take the first that works:
   1. The `parent` in the worktree's `.jam-factory/stack.json`, when the file exists and `git rev-parse --verify --quiet refs/heads/{parent}` finds the branch.
   2. The remote's default branch: `git symbolic-ref --short refs/remotes/{remote}/HEAD`, with the remote prefix dropped. The remote is `upstream` when `git remote` lists it, otherwise `origin`.
   3. `main`, when `git rev-parse --verify --quiet main` finds it.
2. If none works, ask me for the base. Otherwise tell me the base in one line, and don't ask.
3. If the current branch is the base, tell me to create a feature branch and run the skill there. Stop. The factory never creates branches.
4. If the argument is empty and we have not discussed what to build in this conversation, show the **Usage** list of `${CLAUDE_PLUGIN_ROOT}/skills/just-vibe/SKILL.md` and stop.
5. Read the request:
   - **An empty argument**: the request is what we discussed in this conversation. Write the goal, the decisions we made and the constraints. A reader who never saw the conversation must be able to act on it.
   - **An issue number, `#n` or an issue URL**: run `gh issue view {issue} --json number,title,body,url`. The request is the issue's title, URL and body.
   - **Anything else**: the request is the argument, verbatim.
6. Call `start_session` with `category: session` and HEAD as `head`, as `state.md` says. Pass `fields` with this worktree, the repo, the current branch and the base. Set `mode` from the flag, or `default` without one. Set `flow: vibe`, `stage: implement`, `round: 0`, `lastRound: false`, `clarified: false`, `tasksOpen: 1`, every other count `0` and `blocked: null`. If the call fails with `exists`, tell me its message and stop. Use the returned `session` as the session id.
7. Create `request.md` with `write_file`, holding the request, as `state.md` shows.
8. Call `journal_agent` with `title`, `request` and `links`, as **Journal** in `${CLAUDE_PLUGIN_ROOT}/skills/take/SKILL.md` says.
9. Create `tasks.md` with `write_file`, as `state.md` shows, with one task `T1`. Its title names the request in a few words. Set `source: request`, `status: open` and `commit: none`. Its text points to `request.md`.
10. Append a `request` line to `runs.jsonl` with `append_file` and `agent: "main"`. Set its `started` and `ended` to the current time. Set `durationMs: null`.
11. Go to **Implement**.

## Start from the branch

`/jam:feedback` and `/jam:review --fix` route here when the branch holds no live session. This procedure starts a done vibe session for the work already on the branch. The caller gives the mode flag, the branch's open PR and a commit hash, each when it has one. It writes no code and makes no commit.

1. Find the base. With a PR, it is the PR's base branch. Otherwise follow steps 1 to 3 of **New vibe session**.
2. The merge base is `git merge-base {base} HEAD`. Use `{remote}/{base}` when the base is not local. If `git rev-list --count {merge base}..HEAD` prints `0`, tell me the branch has no commit over `{base}` and stop.
3. With a commit hash, check that it is a commit of the branch. It is when `git merge-base --is-ancestor {hash} HEAD` succeeds and `git merge-base --is-ancestor {hash} {base}` fails. Otherwise tell me `{hash}` is not a commit of the branch and stop.
4. Read the request:
   - **With a PR**: the request is the PR's title, URL and body. The `source` is the PR's URL.
   - **Without a PR**: the request is the subject and body of each commit in `{merge base}..HEAD`, oldest first, from `git log --reverse --format='%s%n%n%b'`. The `source` is `branch`.
5. Call `start_session` with `category: session` and HEAD as `head`, as `state.md` says. Pass `fields` with this worktree, the repo, the current branch and the base. Set `mode` from the flag, or `default` without one. Set `flow: vibe`, `origin: branch`, `stage: done`, `round: 0`, `lastRound: false`, every count `0` and `blocked: null`. If the call fails with `exists`, tell me its message and stop. Use the returned `session` as the session id.
6. Create `request.md` with `write_file`, holding the request, as `state.md` shows.
7. Call `journal_agent` with `title`, `request` and `links`, as **Journal** in `${CLAUDE_PLUGIN_ROOT}/skills/take/SKILL.md` says.
8. Create `tasks.md` with `write_file`, holding only its heading. Triage adds the fix tasks.
9. Append a `request` line to `runs.jsonl` with `append_file` and `agent: "main"`. Set its `started` and `ended` to the current time. Set `durationMs: null`.
10. Tell me the session id and the mode in one line. Return the session id to the caller.

## Implement

1. Read `tasks.md` with `read_file`. If `T1` is `done`, set `stage: done` with `update_session` and go to **Done**. If it is `failed`, set it back to `open` with `edit_file`.
2. Run `git status --porcelain` in each git repository. If it prints anything:
   - **`/jam:resume` sent you here**: the changes are the interrupted work of `T1`. Tell me so in one line, and go on.
   - **Anything else**: set `stage: blocked` and `blocked: { "stage": "implement", "reason": "dirty worktree" }`. List the files and stop.
3. **Clarify.** Follow the mode:
   - **`default`**: skip this step when `session.json` holds `clarified: true`. Otherwise judge whether the request is clear. A request is clear when it has one reading, a bounded scope and a checkable result. Tell me your judgement in one line. If it is unclear, ask me until it is clear.
   - **`autonomous`**: ask me nothing.
   - **`interactive`**: restate the request and your approach in a few lines, with the `## Clarifications` and `## Assumptions` that `request.md` holds. Ask me to confirm or correct them, until I confirm.

   In `default` and `interactive` mode, add any answers I gave under `## Clarifications` in `request.md` with `append_file` or `edit_file`, as `state.md` shows. Then set `clarified: true` with `update_session`.
4. **Do the work** in this conversation, with no agent. Take the `started` time for `runs.jsonl` first. Follow the **Implement**, **Test** and **Never** sections of `${CLAUDE_PLUGIN_ROOT}/agents/implementer.md`. The task is the request in `request.md`, with my answers. When step 2 found interrupted work, start from its uncommitted changes. Check them against the request, finish what is missing and keep what is right. When the work hits a choice the request does not settle, follow the mode:
   - **`default` and `interactive`**: ask me.
   - **`autonomous`**: choose alone.
5. With `append_file` or `edit_file`, add the answers I gave during the work under `## Clarifications` and the choices you made alone under `## Assumptions` in `request.md`, as `state.md` shows.
6. Append an `implement` line to `runs.jsonl` with `append_file`, `agent: "main"` and `task: "T1"`. Set `outcome: "failed"` when you cannot finish the work or make the checks pass, and `outcome: "done"` otherwise.
7. **On failure**, when you cannot finish the work or make the checks pass:
   1. In each git repository, restore the tracked files with `git restore --staged --worktree .`.
   2. In each git repository, delete only the untracked files the session created, as `git status --porcelain` lists them.
   3. Set `T1` to `status: failed` with `edit_file`.
   4. Set `stage: blocked` and `blocked: { "stage": "implement", "reason": "<the failure's reason>" }`. Stop.
8. **Commit** as section **4. Commit** of `${CLAUDE_PLUGIN_ROOT}/commands/autonomously.md` says. The request is the task. In each git repository the work changed, the session makes one commit, with a Conventional Commit subject. Take its subject and body from the request and the change. If a commit fails, set `stage: blocked` and `blocked: { "stage": "implement", "reason": "<git's error>" }`. Leave the changes in place. Stop.
9. With `edit_file`, record each commit in the `commit` field of `T1`, as `state.md` shows, and set `T1` to `status: done`. With one `update_session` call, update `tasksOpen` and `tasksDone` and set `stage: done`. Go to **Done**.

## Done

Show me:

- the commits, one line each, from `tasks.md`: short hash and subject
- the assumptions, from `## Assumptions` in `request.md`, when it holds that section
- the session, as `factory:{org}/{repo}/{branch}/{session id}/`

Tell me that `/jam:review` reviews the branch, and `/jam:review --fix` also fixes the findings. Tell me that `/jam:finalize-session` walks the deferred entries, finalizes the session and finishes the branch.

## Blocked

Show me the `blocked` reason. Ask me whether I fixed the cause. On yes, set `stage` to `blocked.stage` and `blocked` to `null`. Then go to that stage.
