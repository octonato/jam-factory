# Request: session-20261223-1814-25add18

- source: description

in the same way that we can toggle hide/show worktrees in the worktree pane, I want to be able to hie/show repos in pane 2

when a repo is hidden, we don't need to poll github for new issues and PR updates. 
When we toggle it back to show, we should

## Clarifications

- What happens to the worktrees of a hidden repo in the Worktrees pane? They stay there. The server keeps polling a hidden repo that has linked worktrees. It stops polling only the hidden repos without linked worktrees.
- How does `H` work once repos can be hidden too? It stays one shared toggle. It shows the hidden worktrees and the hidden repos together, from any pane.

## Assumptions

- `h` hides a repo only in the Repos pane. On a main line of the Worktrees pane it still does nothing.
- The server never polled issues. Jam Board lists them on demand. Unhiding a repo lists its PRs at once and drops its listed issues, so the Issues tab lists them again when it shows the repo.
- `⌘r` on the PRs tab skips the hidden repos without linked worktrees too.
- `enter` on the main line of a hidden repo in the Worktrees pane turns on the shared `H` toggle, so pane 3 can show that repo.
- `~/.jam-factory/tui-hidden.json` holds the hidden repos in a new `repos` list. The server reads it on every poll, so hiding a repo needs no restart.
- The Jam Board page still shows the tile of a hidden repo.
