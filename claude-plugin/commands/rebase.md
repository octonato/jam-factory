---
description: Rebase this branch onto its parent's sync point, or onto the tip of the main branch. Pass a branch to make it the new parent. Never pushes.
argument-hint: "[new parent branch]"
---

Rebase the current branch onto its parent.

What I gave you: $ARGUMENTS

`stack.sh` stands for `sh "${CLAUDE_PLUGIN_ROOT}/scripts/stack.sh"`.

I approve the rebase when I type this command, or when I say yes to your offer to run it. Without either, ask me first.

## Checks

1. If a rebase is in progress, tell me to run `/jam:resolve-conflicts` and stop. One is in progress when the folder at `git rev-parse --git-path rebase-merge` or `git rev-parse --git-path rebase-apply` exists.
2. Run `git status --porcelain --untracked-files=no`. If it prints anything, list the uncommitted changes and stop.
3. Run `git fetch` when the repository has a remote. If it fails, tell me in one line and go on.
4. Run `stack.sh show {new parent}`, or `stack.sh show` when I named none. If it fails, show me its message and stop.

## Act on the state

Follow the `state:` line:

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
