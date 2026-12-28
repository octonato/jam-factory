---
description: Mark HEAD of this branch as its sync point, the commit its child worktrees rebase onto, and message their sessions. Never commits, rebases or pushes.
---

Set the sync point of the current branch to HEAD, and tell the sessions of its child worktrees.

1. Run `git status --short`. If it prints anything, tell me in one line that the sync point leaves the uncommitted changes out. Go on.
2. Run `sh "${CLAUDE_PLUGIN_ROOT}/scripts/stack.sh" sync`. If it fails, show me its message and stop.
3. Show me the commits since the previous sync point:
   - With a previous sync point that `git merge-base --is-ancestor {previous} HEAD` accepts, run `git log --oneline {previous}..HEAD`.
   - With one that it refuses, tell me the branch was rewritten since the last sync.
   - With `none`, tell me this is the first sync.
4. With no `child:` line, tell me the branch has no child worktree and stop.
5. Call `ListAgents` once. For each `child:` line, take the interactive sessions whose name is exactly the `session:` value on the next line. Skip this session.
6. Send each of those sessions the message below with `SendMessage`. Address it by its name, plus its `[ref]` when several sessions have that name.
7. For each child worktree, tell me in one line how many sessions got the message. With none, say that its next session reports the sync point when it starts. If a send fails, show me the error and go on.

## Message

```
The parent branch {branch} has a new sync point, {short hash}.
It adds: {the subjects of the commits from step 3, or "a rewritten history"}.
Finish what you are doing, then tell your user and offer to run /jam:rebase {branch}. Run it only after their OK.
```

On the first sync, leave out the second line.
