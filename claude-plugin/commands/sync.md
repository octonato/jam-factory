---
description: Mark HEAD of this branch as its sync point, the commit its child worktrees rebase onto, and ask one session of each to rebase. Never commits, rebases or pushes.
---

Set the sync point of the current branch to HEAD, and ask one session of each child worktree to rebase.

1. Run `git status --short`. If it prints anything, tell me in one line that the sync point leaves the uncommitted changes out. Go on.
2. Run `sh "${CLAUDE_PLUGIN_ROOT}/scripts/stack.sh" sync`. If it fails, show me its message and stop.
3. Show me the commits since the previous sync point:
   - With a previous sync point that `git merge-base --is-ancestor {previous} HEAD` accepts, run `git log --oneline {previous}..HEAD`.
   - With one that it refuses, tell me the branch was rewritten since the last sync.
   - With `none`, tell me this is the first sync.
4. With no `child:` line, tell me the branch has no child worktree and stop.
5. Call `ListAgents` once. For each `child:` line, take the interactive sessions whose name is exactly the `session:` value on the next line. Skip this session. When several sessions have that name, take only the one that started first.
6. Send each session you took the message below with `SendMessage`, whether it is idle or busy. Address it by its name, plus its `[ref]` when several sessions have that name.
7. For each child worktree, tell me in one line whether a session got the message. When you skipped other sessions of the worktree, say how many. With no session, say that its next session reports the sync point when it starts. If a send fails, show me the error and go on.

## Message

```
The parent branch {branch} has a new sync point, {short hash}.
It adds: {the subjects of the commits from step 3, or "a rewritten history"}.
Finish what you are doing, then run /jam:rebase {branch}. If you are idle, run it now. This is an automatic rebase from /jam:sync.
```

On the first sync, leave out the second line.
