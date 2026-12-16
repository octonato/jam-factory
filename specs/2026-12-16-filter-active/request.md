# Request: session-20261216-1907-3a7e2af

- source: description

in worktree pane, add a quick filter:
`a` toggle (hide/show) the workstrees without an session

the goal is to quickly filter out all worktree where nothing is happening and only show those with ongoing agentic sessions

## Clarifications

- Q: How should the UI name the session? A: An "agentic session", not a "Claude session", since another harness can run it.

## Assumptions

- A worktree has a session when it holds at least one agentic session, read from its agent state files. A Rex session alone does not count.
- `a` works only while the Worktrees pane has the focus. It does nothing in the Repos pane and pane 3.
- The toggle starts off on each launch and is not saved.
- The Worktrees pane title reads `[1]-Worktrees · active` while the filter is on. An empty pane reads "No worktrees with an agentic session".
- The filter combines with the hidden worktrees and the `/` filter.
- The desktop crate does not build on Linux (macOS-only Tauri events). The gates ran on every other crate.
