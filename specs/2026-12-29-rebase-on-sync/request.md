# Request: session-20261229-1737-1541663

- source: description

when a parent agent sends a /jam:sync notification to downstream worktree, the agent in the worktree should automatically run a /jam:rebase as soon as it can. 

If it's busy running some other task, fine. We wait, but if it's idle it should start to rebase with its parent. 

There is always the change that we are running two session on the child side, but that's rare. 
If we can run it only in one child, the better. Maybe we can have a look at the stack file and only run it on the first session?

## Assumptions

- The stack file holds no sessions. `/jam:sync` picks the session that started first from `ListAgents`, and messages only that one.
- The message approves only a rebase onto the recorded parent. Every other question of `/jam:rebase`, such as an ambiguous conflict, still goes to the user.
- When uncommitted changes stop the rebase, the session says so and rebases once they are committed.
- A session that got no message, such as one that starts after the sync, still offers the rebase and waits for an OK.
