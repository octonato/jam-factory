# Request: session-20261210-1939-43af7c9

- source: description

Some new shortcut mappings:

- remove the `b` binding
- `o` opens the branch on github (if there is an open PR) 
- `cmd+o` opens the worktree page on the browser
- `option+o` replaces `b`: opens worktree page jam board

When opening the worktree page in the browser, we don't show the github tab, that's already the case.
However, the GitHub icon is configure to open on a new window. I want it to open on the same window.

## Clarifications

- Q: In the TUI, what should `o` open for a worktree row with an open PR? A: The PR page. Also, `o` on a main branch line opens the project's GitHub page.
- Q: What does "same window" mean for the GitHub icon of the worktree page in a browser? A: Same tab: the board tab goes to the GitHub page.
- Q: Node is not on PATH in the session shell, so the dashboard tests cannot run. Commit anyway? A: Commit anyway. The user runs `just test`.

## Assumptions

- `o` on a worktree row and on a main line uses the server's existing `github` open tool (`POST /api/open/github`). On a main line, the tool runs in the main checkout. It opens the repo page there, because the base branch has no open PR.
- `o` on a row without an open PR shows the footer notice `{branch} has no open PR`.
- `⌘o` opens `http://127.0.0.1:{port}/dashboard.html#/worktree/{path}` with the macOS `open` command. The new `Api::page_url` builds the URL.
- `⌘enter` still opens the row in Jam Board Desktop, next to `⌥o`.
- `⌥o` arrives as `o` with Alt only when the terminal sends Option as Alt. Without that, macOS sends `ø`, which no key handles.
- The footer swaps `b board` for `o github`. `⌘o` and `⌥o` show only on the help page, because the footer has no room for them.
- In a browser, the dashboard's GitHub action reads `GET /api/github` and moves the tab there. That covers the worktree card icon and the `o` key. `/api/github` gives the same URL as the desktop GitHub tab: a PR note, the branch's PR, an issue note, else the repo. Jam Board Desktop still posts to `/api/open/github`.
