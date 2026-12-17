---
name: finalize-session
disable-model-invocation: true
description: "Finish the branch: walk through the session's deferred entries, commit its spec files and finalize the session, then write the PR description or squash-merge into the base, as the repo's prEnabled says. Never pushes."
argument-hint: "[-m|--merge]"
allowed-tools: Bash(git rev-parse *), Bash(git branch --show-current), Bash(git status *), Bash(git log *), Bash(date *), mcp__plugin_jam_jam-factory
model: sonnet
effort: medium
---

Finish my current branch.

What I gave you: $ARGUMENTS

Worktree: !`git rev-parse --show-toplevel`

Current branch: !`git branch --show-current`

HEAD: !`git rev-parse --short HEAD`

Read `${CLAUDE_PLUGIN_ROOT}/skills/take/state.md` before you start. It holds the tools and the format of every file this skill writes.

## Where things are

- **Worktree**: the value above. It is the main checkout or a linked worktree.
- **Git repositories**: the worktree, plus each folder below it that holds a `.git` entry. A project can hold subprojects with their own git repositories. Every `git status` in **Checks** runs in each git repository.
- **Branch**: the last segment of the current branch. For `octonato/rate-limit`, it is `rate-limit`.
- **Repo**: the name of the worktree's parent folder.
- **Org**: the name of the folder above the repo folder. For the worktree `~/Sources/octonato/jam-factory/rate-limit`, the org is `octonato` and the repo is `jam-factory`.
- **Session id**: the id of the branch's live session, such as `session-20261104-0912-3f00486`. **Checks** finds it.
- **Session**: the session named by `org`, `repo`, `branch` and `session id`. The tools of the `jam-factory` MCP server read and write its files, as `state.md` says. Every file path in this skill, such as `deferred.md` or `tasks.md`, is relative to the session.

If the `jam-factory` tools are missing, tell me to run `just install` in the `app/` folder of the jam-factory repository. Then stop.

Each change to `session.json`, such as "set `stage: implement`", is an `update_session` call.

## Flags

Take the flags out of what I gave you:

- `-m` or `--merge`: squash-merge without asking me, as **Squash merge** says. It applies only when `prEnabled` is `false`.

If I passed anything else, show me the usage `[-m|--merge]` and stop.

## Checks

Stop with a message on the first check that fails.

1. If the current branch is empty, HEAD is detached. Tell me to switch to a feature branch and stop.
2. Find the session. Call `list_sessions` with `org`, `repo`, `branch` and `category: session`. When it lists a session, use its `session` value as the session id. Read its `session.json` with `read_file`.
3. Find the base. With a session, it is the session's `base`. Without one, take the first that works:
   1. The remote's default branch: `git symbolic-ref --short refs/remotes/{remote}/HEAD`, with the remote prefix dropped. The remote is `upstream` when `git remote` lists it, otherwise `origin`.
   2. `main`, when `git rev-parse --verify --quiet main` finds it.

   If none works, ask me for the base. When the base branch is not local, use `{remote}/{base}` in the `git log` and `git diff` commands of this skill.
4. If the current branch is the base, tell me to run the skill on a feature branch and stop.
5. Run `git status --porcelain` in each git repository. If it prints anything, list the uncommitted changes and stop.

Then follow the case that fits:

- **No live session**: tell me in one line that the branch has no live session, and that you skip the deferred walk, the journal and the finalize step. Call `repo_config` as step 2 of **Finalize** says. Go to **PR description** when `prEnabled` is `true` or absent, or to **Squash merge** when it is `false`.
- **A live session**: read `tasks.md` with `read_file`. A `not_found` error means it holds no task. List the session's files with `list_files`. The session must hold `stage: done` and a null `feedbackImport`, `tasks.md` must hold no `open` or `failed` task, and the file list must hold neither `feedback-pending.md` nor `round-{session.round + 1}/reviews/github-feedback.md`. Captures in completed rounds do not block finalization. If any check fails, tell me what is not ready, tell me to run `/jam:resume`, and stop before **Deferred walk** or **Finalize**. When all checks pass, tell me the session id in one line and go to **Deferred walk**.

## Deferred walk

Read `deferred.md` with `read_file`. A `not_found` error means it holds no entry. The walk covers each entry without the line `- reviewed: yes`, in file order. An open question that triage deferred is such an entry.

- **No entry to cover**: ask me nothing. Go to **Write the journal**.
- **N entries to cover**: ask me with **AskUserQuestion** whether to walk through the N entries. Offer `Walk` and `Skip`. Ask in every mode. Only my answer skips the walk. On `Skip`, go to **Write the journal**.

For each entry, in order:

1. Show its ID, title, location, problem and suggested fix.
2. Read the code it names. Give your assessment in one or two sentences: fix it, dismiss it, keep it or open an issue for it, and why.
3. Ask me with **AskUserQuestion**. Offer `Fix`, `Dismiss`, `Keep` and `Issue`. Put your assessment first and mark it `(Recommended)`. I may answer in chat instead. When I raise a question or a doubt, discuss it with me, then ask again until I decide.
4. Record my decision, as **Record a decision** says.

After the last entry:

- If any entry became a `Fix` task, tell me to run `/jam:resume` to implement the tasks, then `/jam:finalize-session` again. Stop. `/jam:resume` implements and commits the tasks, then sets `stage: done` without a new verify round.
- Otherwise go to **Write the journal**.

### Record a decision

Add each task or entry at the end of its file with `append_file`. When the file does not exist, create it with `write_file`, with its heading from `state.md`. A new task or entry takes the next free number.

- **`Fix`**: add an `open` task to `tasks.md`, with `commit: none`. Its title is the entry's title, and its source is `deferred E{k}`. Its text holds the problem, the location, the suggested fix and our notes. Remove the entry from `deferred.md`.
- **`Dismiss`**: add an entry to `decisions.md`. Take its title, `round`, `location` and problem from the deferred entry. The reason is my reason. If I gave none, use your assessment and say so: `per assessment: {reason}`. Remove the entry from `deferred.md`.
- **`Keep`**: add the line `- reviewed: yes` after the entry's `- issue:` line.
- **`Issue`**: draft the issue as `${CLAUDE_PLUGIN_ROOT}/commands/gh-issue-create.md` says, with the entry as my input. Show me the draft, then open it with `gh issue create --web`. Ask me for the issue's URL once I submit it. Set the entry's `issue` to that URL, or leave `none` when I give none. Add the line `- reviewed: yes` after its `- issue:` line.

Change `deferred.md` with `edit_file`. Include the entry's `### E{k}` heading in `old_str`. To remove an entry, pass the whole entry, from its heading to the line before the next heading, as `old_str`, and an empty `new_str`.

Then recount `tasksOpen` from `tasks.md`, `dismissed` from `decisions.md`, and `deferred` and `issued` from `deferred.md`. Update them with one `update_session` call. After a `Fix`, set `lastRound: true` and `stage: implement` in the same call.

## Write the journal

This section runs only with a live session. Make each journal call as **Journal** in `${CLAUDE_PLUGIN_ROOT}/skills/take/SKILL.md` says.

1. Call `journal_agent` with `deferred: true`. Pass one `discussion` bullet per entry we discussed in the walk: its title, my decision and the reason.
2. Call `journal_dev` with a one-sentence `summary` of what the session did, from `spec.md`, or from `request.md` when the session holds no `spec.md`. Pass the URLs of the session's issue and of the branch's PR in `links`, when you know them. Pass no `round`.

Go to **Finalize**.

## Finalize

1. Read the session files the next steps need, with `read_file`: `spec.md`, or `request.md` when the session holds no `spec.md`, plus `deferred.md` and `decisions.md`. A `not_found` error means the file does not exist.
2. Call `repo_config` with `org` and `repo`. A `not_found` error means the repo has no `repos` entry: it has no `specDir`, and `prEnabled` is absent. On any other error, show it and stop.
3. With a `specDir`, call `commit_session`. On an error, show its code and message, and stop.
4. Call `finalize_session`. On an error, show its code and message, and stop.
5. Tell me in one line that the session is finalized. Name the `folder` when `commit_session` returned one.

Go to **PR description** when `prEnabled` is `true` or absent, or to **Squash merge** when it is `false`.

## PR description

With `--merge`, tell me in one line that it applies only when `prEnabled` is `false`, and go on.

1. Draft a title and a description.
   - Read the repo's commit style from `git log --format=%s -20 {base}`. The title follows it.
   - The description is short. It holds what helps a reviewer: what the change does, the design decisions and assumptions from `spec.md` or `request.md`, and the deferred entries left, with their issues.
   - With a session, draft both from the session files you read in **Finalize**. Without one, draft them from `git log {base}..HEAD` and `git diff {base}...HEAD`.
2. Write the draft as YAML, with the keys `title` and `description`. Quote the title. Write the description as a `|` block:

   ```yaml
   title: "feat(skills): add /jam:finalize-session"
   description: |
     Adds /jam:finalize-session ...
   ```

3. Show me the YAML in full. When `.nogit/pr-description.yaml` exists in the worktree, tell me that the write replaces it. Ask me with **AskUserQuestion** to approve it or ask for changes. Apply my changes and show the YAML again, until I approve it.
4. Write it to `.nogit/pr-description.yaml` in the worktree with the **Write** tool. Create `.nogit/` when missing.
5. Tell me the file's path. I open the PR.

## Squash merge

1. Draft the squash commit message: a title in the repo's commit style and a short body. Draft it from the same sources as step 1 of **PR description**.
2. Find the main checkout: the `location` from `repo_config`, or the `main` folder next to the worktree when the repo has no `repos` entry. Check it:
   - The folder exists.
   - `git -C {main checkout} branch --show-current` prints the base.
   - `git -C {main checkout} status --porcelain` prints nothing.

   When a check fails, tell me what is wrong. Ask me for another path, or to fix it. Then check again.
3. Show me the message in full, the current branch and the main checkout. With `--merge`, go to step 4. Otherwise, ask me with **AskUserQuestion**. Offer `Merge`, `Edit message` and `Don't merge`. On `Edit message`, apply my changes, show the message again and ask again. On `Don't merge`, tell me the branch is not merged and stop.
4. On `Merge`, in the main checkout:
   1. Run `git merge --squash {current branch}`, with the full branch name.
   2. Write the message to a file under `$TMPDIR`. Run `git commit -F {message file}`. Git uses my config. Delete the file after the commit.
5. When the merge conflicts or the commit fails, run `git reset --merge` in the main checkout. Show git's message and stop.
6. Show the new commit's short hash and subject, from `git log -1 --format='%h %s'` in the main checkout.

## Rules

- You never push and never open a PR.
- You never delete a branch or a worktree.
- You merge only after I pick `Merge`, or when I passed `--merge`.
- Show the YAML and the commit message in full before you write the file or merge.
- Ask every question with **AskUserQuestion**, in every mode. I may answer in chat instead.
- Read and write the session's files only with the `jam-factory` tools, as `state.md` says.
- Keep me posted with one short line per section. For example: `finalize-session: deferred walk done, 1 kept, 2 dismissed → finalize`.
