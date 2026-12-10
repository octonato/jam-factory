# Spec: /jam:finalize-session

## Problem

A build or vibe session in `default` or `autonomous` mode ends with deferred findings and open questions that I never saw. Triage defers every valid nit and every open question without asking. Then I finish the branch by hand: archive the session on Jam Board, write the PR description, or squash-merge into `main`.

## Goal

A new command, `/jam:finalize-session`, finishes the branch in one run:

1. It walks me through the deferred entries, one by one.
2. It archives the session, with the same commit of the spec files as Jam Board's **Commit and archive**.
3. It writes a PR description to `.nogit/`, or squash-merges the branch into the base, as the repo's new `prEnabled` setting says.

## Config: `prEnabled`

- `prEnabled` is an optional field of a `repos` entry in `~/.jam-factory/config.json`, next to `specDir`.
- It is a boolean. A missing field means `true`. Any other JSON type is a config error, as for the other fields.
- `true`: I open a PR for the branch. `false`: I merge the branch into the base myself, without a PR.

## MCP tools

Two new tools on the `jam-factory` server.

### `repo_config`

- Takes `org` and `repo`.
- Returns the `repos` entry of `org/repo`: `location` (expanded, with its default), `github` (with its default), `specDir` (or null) and `prEnabled` (default `true`).
- Fails with `not_found` when `repos` has no entry for `org/repo`, and with the config error when the config is invalid.

### `commit_session`

- Takes `org`, `repo`, `branch` and `session`.
- Does exactly what Jam Board's **Commit and archive** does: it commits the session's Markdown files to `{specDir}/{date}-{branch}` on the session's branch, then archives the session. Same folder naming, rename on clash, refusals, undo on failure and commit message. The README's **Commit and archive** section is the reference.
- Returns the folder it committed.
- Its errors keep the three cases of today's `CommitError`: refused (nothing changed), failed (changes undone) and not archived (the commit stays).
- One implementation: move the commit-and-archive code out of `app/core` into code the MCP server can call. Jam Board's endpoint runs the same code. Its behaviour and its tests stay as they are.

## The command

`/jam:finalize-session` takes no argument. It ships in the four plugins: Claude Code, Codex, Gemini and Antigravity, in the layout each one uses for the other commands.

### 1. Checks

Stop with a message on the first that fails:

- HEAD is detached.
- The current branch is the base. The base is the session's `base`, or, without a session, the base `/jam:take` finds.
- A git repository of the worktree has uncommitted changes. List them.

Find the branch's live session with `list_sessions` and `category: session`.

- **No live session**: skip steps 2 and 3. Tell me in one line.
- **A live session**: its `stage` must be `done`, `feedbackImport` null, and `tasks.md` must hold no `open` or `failed` task. Otherwise tell me to run `/jam:resume` and stop.

### 2. Deferred walk

The walk covers each `deferred.md` entry without `- reviewed: yes`. An open question that triage deferred is such an entry.

- With no entry to cover, ask nothing and go on.
- Otherwise, ask me whether to walk through the N entries, with the options `Walk` and `Skip`. Ask in every mode. Only my answer skips the walk.

For each entry, in order:

1. Show its ID, title, location, problem and suggested fix.
2. Read the code it names. Give your assessment in one or two sentences: fix, dismiss, keep or open an issue, and why.
3. Discuss it with me until I decide. Then ask me with the options `Fix`, `Dismiss`, `Keep` and `Issue`, with your assessment first and marked `(Recommended)`. I may answer in chat.
4. Record the decision:
   - `Fix`: add an `open` task to `tasks.md`, with the entry's title, the source `deferred E{k}` and a text holding the problem, the location, the suggested fix and our notes. Remove the entry from `deferred.md`.
   - `Dismiss`: add an entry to `decisions.md` with my reason, and its `round` and `location` from the deferred entry. Remove the entry from `deferred.md`.
   - `Keep`: add `- reviewed: yes` to the entry.
   - `Issue`: draft the issue as `/jam:gh-issue-create` does, show it to me, and open it with `gh issue create --web`. Ask me for the URL once I submit it. Set the entry's `issue` to it, or leave `none` when I give none. Add `- reviewed: yes`.

After the last entry, update `tasksOpen`, `dismissed`, `deferred` and `issued`.

If any entry became a `Fix` task, set `lastRound: true` and `stage: implement`. Tell me to run `/jam:resume` to implement the tasks, then `/jam:finalize-session` again. Stop. `/jam:resume` then implements and commits the tasks and goes to `done` without a new verify round.

### 3. Archive

1. Read the session files the next step needs: `spec.md` or `request.md`, `deferred.md` and `decisions.md`.
2. Call `repo_config`.
3. With a `specDir`, call `commit_session`. Without one, call `archive_session`.
4. On an error, show it and stop. When the commit stayed but the archive failed, tell me to archive the session on Jam Board with **Archive only**.

### 4a. `prEnabled` true or absent: PR description

1. Draft a title and a description. The title follows the repo's commit style. The description is short. It holds what helps a reviewer: what the change does, the design decisions and assumptions from the spec, and the deferred entries left, with their issues. Without a session, draft it from `git log {base}..HEAD` and the diff.
2. Show me the YAML. Apply my edits until I approve it.
3. Write it to `.nogit/pr-description.yaml` in the worktree. Create `.nogit/` when missing. When the file exists, tell me before you replace it.

```yaml
title: "feat(skills): add /jam:finalize-session"
description: |
  Adds /jam:finalize-session ...
```

### 4b. `prEnabled` false: squash merge

1. Draft the squash commit message: a title in the repo's commit style and a short body, from the same sources as 4a.
2. Find the main checkout: the `location` from `repo_config`, or `../main` without a `repos` entry. It must exist, have the base branch checked out and have no uncommitted changes. Otherwise tell me what is wrong and ask me for the path, or to fix it.
3. Show me the message, the branch and the main checkout. Ask me to merge, edit the message or not merge.
4. On `Merge`, in the main checkout, run `git merge --squash {branch}`, then `git commit` with the message. Git uses my config.
5. On a conflict or a failed commit, run `git reset --merge` in the main checkout, show git's message and stop.
6. Show the new commit's short hash and subject.

Never push. Never delete the branch or the worktree.

## Other changes

- `state.md`, in all four plugins: a `deferred.md` entry may hold `- reviewed: yes`. A task source may be `deferred E{k}`. A removed entry's ID is never reused.
- The **Done** section of `/jam:take` (`take/SKILL.md` and `take/vibe.md`, in all four plugins) tells me that `/jam:finalize-session` walks the deferred entries and finishes the branch, in place of the reminder to push, merge or open a PR.
- README: the command, `prEnabled`, `repo_config` and `commit_session`.
- `GLOSSARY.md`: the deferred walk and `prEnabled`, per `AGENTS.md`.

## Assumptions

- "Open questions" are the deferred entries: triage defers every open question in `default` and `autonomous` mode. In `interactive` mode, I decided them already.
- The command handles only build and vibe sessions (`category: session`). A review session is not finalized.
- A `Fix` decision does not start a new verify round.
- The PR description file is `.nogit/pr-description.yaml`. `.nogit/pr.md` keeps its meaning for Jam Board.
- The merge targets the base, which is `main` here.

## How to check

- `just` gates in `app/` pass: build, tests, formatter.
- Tests cover `prEnabled` parsing (missing, `true`, `false`, wrong type), `repo_config` and `commit_session`, and the board's **Commit and archive** still passes its tests.
- On this session: the walk covers its deferred entries, `commit_session` commits the spec files to `specs/` and archives it, and the squash merge lands on `main`.
