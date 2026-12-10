# Request: session-20261210-1908-b2a215b

- source: description

sometime agents will create temporay branches, they should be filter out from the panes
we have done this for the Jam Board Desktop. Apply the same rules to the TUI

## Assumptions

- The Desktop rule is the one in `app/core/dashboard/dashboard.html`: it drops worktrees whose path starts with `/tmp/`, `/private/tmp/`, `/var/folders/` or `/private/var/folders/`. The TUI copies the same four prefixes.
- The TUI drops those worktrees when it reads `/api/repos`, so they leave every pane: Mine, Reviews and the Repos counts.
- The Desktop also tells the user when a PR checkout lands in an agent worktree. The TUI does the same: the checkout shows a notice and opens no Rex session.
