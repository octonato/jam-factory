# Request: session-20261210-1814-a09016b

- source: description

I want to be able to hide items from the list in the TUI
h - hides a worktree
H - toggle between hide and show hidden items

When main branch only have hidden items, we should not display it on the panes

## Clarifications

- Should hidden worktrees stay hidden after the TUI restarts? Persist them to a file: `~/.jam-factory/tui-hidden.json` holds the hidden worktree paths.
- With `H` showing hidden items, how do they look, and what does `h` do on one? Hidden rows render dimmed. `h` on a hidden row unhides it; `h` on a visible row hides it.

## Assumptions

- `h` works on worktree rows in the Own work and Reviews panes. It does nothing on a main line.
- `H` works from any pane, and the TUI does not keep its state across restarts.
- The Repos pane lists every repo, hidden worktrees or not.
- The file is `{"worktrees": [...]}`. A save drops the paths that no longer exist on disk.
- A read or write failure of the file shows in the footer. A failed read starts with no hidden worktree.
- The footer labels are `h hide` and `H hidden`.
