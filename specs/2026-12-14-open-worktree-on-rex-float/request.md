# Request: session-20261214-1854-319e10f

- source: description

when a worktree is selected, if use type `f` we open it on a Rex floating pane
when on a main branch, `f` open on the main branch

and when we create a worktree from the board, we don't need to initiate a rex session. Just create the worktree

## Assumptions

- The request is about Jam Board TUI (`app/tui`). `f` opens a shell in a new Rex floating layer over the window that holds the TUI. The TUI finds that window from `$REX_BLOCK` with `rex block inspect`.
- The floating layer covers 80% of the window, centred, and takes focus. Its label is the last segment of the branch, or the repo name on a main line.
- Outside Rex, `f` shows the error "Jam Board TUI does not run in Rex".
- `f` on a main line works in both the Worktrees and the Repos pane, and opens the main checkout.
- `NewWorktree` lost its `author` field: only the Rex session label used it.
