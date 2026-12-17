# Request: session-20261217-1743-3efd5ba

- source: description

add a second filter for the worktree pane
`w` toggle the filter

the goal is to only show worktree that have a terminal running

and we can also have an option to clean up a stray active session
in a few occasions, I observed that the TUI display an active session while there is no open terminal
that happens when a stray agent file stays in jam-factory
we can use cmd+d for this. 

and, last but not lease, check if the help page is up to date

## Assumptions

- "A terminal running" means the worktree has a Rex session, the same signal as the Rex mark `▶`.
- The `w` toggle is the terminal filter. It combines with the active filter, the hidden worktrees and the `/` filter. The pane title reads `terminal` while it is on.
- ⌘d on a worktree row deletes every `.json` file in `{worktree}/.jam-factory/agents/`, with no confirmation. A live session writes its file again on its next hook. The footer shows how many files it deleted.
- ⌘d works on any worktree row, with or without a Rex session.
- Help page check: added `w` and ⌘d. The worktree footer listed `z` for Zed, but the key is `e`. Fixed the footer.
