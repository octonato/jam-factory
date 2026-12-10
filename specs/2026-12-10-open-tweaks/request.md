# Request: session-20261210-2026-eed4ca5

- source: description

we will revert some things:
- `o` opens in jam board (desktop)
- `cmd+o` opens in browser
- `o` in PRs listing: open in jam board if there is a checkout, otherwise open in github
- `option+o` opens jam boras' worktre in browser

hitting `o` on branch is broken. It's giving Not Found. 
Note, it should use the github slug from config if present. The local slug might differ from the github one

## Clarifications

- Q: On a worktree row, what does `⌘o` open in the browser? A: The open PR on GitHub. Without an open PR, show the notice `{branch} has no open PR`.
- Q: On a main line, what do `o` and `⌘o` do? A: `o` opens the repo on GitHub, with the config slug. Nothing else changes there.
- Q: In the PRs modal, when is a PR checked out? A: When a linked worktree holds its branch. `o` then opens that worktree in Jam Board Desktop. Otherwise it opens the PR on GitHub.

## Assumptions

- The TUI builds GitHub URLs from the `github` field of `/api/repos`, which holds the config slug, else the local `org/repo`. It opens them with the macOS `open` command, through the new `Action::Browse`. The server's `github` open tool is no longer used by the TUI.
- The Not Found came from `o` on a main line: `POST /api/open/github` accepts only linked worktrees, so a main checkout path got a 404.
- `⌘enter` still opens a worktree row in Jam Board Desktop.
- The PRs modal stays open after `o`.
- The dashboard changes of the previous commit stay as they are.
- The footer shows `o board` on a worktree row and `o open` in the PRs modal.
- `jam-board` does not compile on Linux (`RunEvent::Opened` is macOS-only), so clippy ran on `jam-board-tui` alone. The dashboard tests did not run: the change does not touch the dashboard.
