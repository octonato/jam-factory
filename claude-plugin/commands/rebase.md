---
description: Bring this branch up to date with the branch it tracks, or with its parent when it tracks none. Pass a branch to rebase onto it and make it the parent. Never pushes.
argument-hint: "[parent branch]"
---

With no argument, bring the current branch up to date with the branch it tracks, or with its parent when it tracks none. With a branch, rebase onto that branch and make it the parent.

What I gave you: $ARGUMENTS

`stack.sh` stands for `sh "${CLAUDE_PLUGIN_ROOT}/scripts/stack.sh"`.

I approve the rebase when I type this command, when I say yes to your offer to run it, or when it is an automatic rebase. Otherwise, ask me first.

## Automatic rebase

A rebase is automatic when a `/jam:sync` message from another session asks for `/jam:rebase {parent}`. The message approves only a rebase onto the recorded parent.

1. Finish the task you are on first. When you are idle, start at once.
2. Tell me in one line that the parent has a new sync point and that you are rebasing onto it.
3. Run **Checks** with the parent that the message names. When `parent:` differs from `recorded parent:`, change nothing, tell me and stop.
4. When uncommitted changes stop the rebase, tell me. Run it once they are committed, without asking me again.

Every other step that asks me something still asks me.

## Checks

1. If a rebase is in progress, tell me to run `/jam:resolve-conflicts` and stop. One is in progress when the folder at `git rev-parse --git-path rebase-merge` or `git rev-parse --git-path rebase-apply` exists.
2. Run `git status --porcelain --untracked-files=no`. If it prints anything, list the uncommitted changes and stop.
3. Run `git fetch` when the repository has a remote. If it fails, tell me in one line and go on.
4. When I named a branch, run `stack.sh show {branch}` and go to **Act on the state**. When I named none, run `stack.sh tracked` and go to **Follow the tracked branch**.

If a `stack.sh` command fails, show me its message and stop.

## Follow the tracked branch

`{tracked}`, `{target}` and `{fork}` are the values that `stack.sh tracked` printed. Follow its `state:` line:

- **`none`** or **`parent`**: run `stack.sh show` and go to **Act on the state**.
- **`current`**: tell me the branch holds everything on `{tracked}`. Run `stack.sh show`. When its state is `rebase` or `record`, tell me that `/jam:rebase {parent}` moves the branch onto its parent. Stop.
- **`behind`**: note HEAD. Run `git merge --ff-only {target}`. Show me the old and the new HEAD. Stop.
- **`rewritten`**: tell me `{tracked}` was rewritten and that it leaves out no change from a commit with my git email, merge commits aside. Note HEAD. Run `git reset --keep {target}`. Show me the old and the new HEAD. Stop.
- **`dropped`**: `{tracked}` was rewritten without some commits that I pushed.
  1. Tell me so, and list these commits from the `dropped:` lines. When `git config user.email` prints nothing, tell me the list covers every author.
  2. Ask me to confirm that the branch can lose them. Without my yes, change nothing and stop.
  3. Note HEAD. Run `git reset --keep {target}`. Show me the old and the new HEAD. Stop.
- **`diverged`**: both sides have commits.
  1. Show me `git log --oneline {fork}..HEAD`, the commits the rebase replays onto `{tracked}`.
  2. Run `stack.sh show` to find the parent. Tell me when the list includes commits that are already on the parent. When the parent is the main branch, check its upstream too.
  3. Ask me to confirm. Without my yes, change nothing and stop.
  4. Note HEAD. Run `git rebase --onto {target} {fork}`. Follow steps 4 and 5 of **Rebase** for a conflict or an abort.
  5. Show me the old and the new HEAD. Stop.

If `git merge` or `git reset` fails, show me git's error and stop. Except through **Act on the state**, this section records no parent.

## Act on the state

Follow the `state:` line of `stack.sh show`:

- **`current`**: tell me the branch is up to date with its parent. Stop.
- **`unsynced`**: tell me the parent has no sync point, and to run `/jam:sync` in the parent's worktree. Stop.
- **`rewritten`**: tell me the parent was rewritten after its last sync, and to run `/jam:sync` in the parent's worktree. Stop.
- **`gone`**: tell me the parent no longer exists. Run `stack.sh show {main branch}`, with the `main branch:` value, and follow the state it prints.
- **`record`**: the branch already holds the target. Go to **Record the parent**.
- **`rebase`**: go to **Rebase**.

## Rebase

1. If `fork in history:` is `no`, the branch was rebased without this command. Show me `git log --oneline -20` and ask me for the last commit that belongs to the parent. Use it as the fork.
2. When `parent:` differs from `recorded parent:`, the rebase leaves out the old parent's commits. Show them to me with `git log --oneline {target}..{fork}`. Ask me to confirm that `{parent}` holds their work, merged or squash-merged. Without my yes, stop. Skip this step when the list is empty.
3. Note HEAD. Run `git rebase --onto {target} {fork}`.
4. On a conflict, read `${CLAUDE_PLUGIN_ROOT}/commands/resolve-conflicts.md` and follow it until the rebase ends.
5. If the rebase was aborted, tell me and stop. Record nothing.

## Record the parent

1. Run `stack.sh set {parent} {target}`.
2. When `parent:` differs from `recorded parent:`, update the base of the branch's live session. Find the session as steps 1 and 2 of **Checks** in `${CLAUDE_PLUGIN_ROOT}/skills/finalize-session/SKILL.md` say. Call `update_session` with `base` set to the parent. Skip this step when the branch has no live session or the `jam-factory` tools are missing.
3. Show me the old HEAD, the new HEAD and `git log --oneline {target}..HEAD`.
4. When `stack.json` holds a `syncPoint`, tell me to run `/jam:sync` once the branch is ready for its child worktrees.

## Rules

- You never push.
- You never run `git rebase --skip` or `git rebase --abort` without my approval.
