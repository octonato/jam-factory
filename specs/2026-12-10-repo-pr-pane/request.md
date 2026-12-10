# Request: session-20261209-1849-fa29d00

- source: description

add a new pane at the bottom, listing the repo main branch. Shortcut '3'
This should contain similar info as JB desktop tiles, but not notificaiton is needed.
Table headers and columns
Name | PRs | Worktrees | Terminals | version 

name = from config
PRs = number of PRs
Worktree = number of worktrees checkout locally
Termiansl = number of terminals (rex) running 
version = version in github if any

Enter on main branch open PRs list in a modal. 
I can then navigate over the PRs, checkout wiht c or checkout and start review with r
After checkout with c, we open the folder on a new Rex session. 
When hitting r the same. Checkout, open Rex session, start claude by passing /jam:review 

Check the columns we have in odeck
Also add the diff state and status.
Esc dismiss the modal

selecting main branch allows for creating a new branch (t for worktree)

On the 'my work' and 'reviews' panes, we should also be able select the main branch line. 
There we can also hit Enter to open the PRs modal or create a new worktree using t

## Clarifications

- After the first commit, I asked for lazygit-style pane titles, all lowercase: `[1] own work`, `[2] reviews` and `[3] repos`.
- The glossary renames the My work pane to the Own work pane, to match its title.

## Assumptions

- The pane is named **Repos** (`[3] repos`). Like the board, it skips a repo the server cannot list. The footer still shows that repo's error.
- `Name` is the config name, else the GitHub name, else the repo name, as on the desktop tile.
- `PRs` counts the cached open PRs. It is blank before the first listing.
- `Worktrees` counts the linked worktrees, without the main checkout.
- `Terminals` counts the Rex sessions whose label names a worktree of the repo.
- `Version` comes from `GET /api/repos/github/cached`. The TUI fetches it with `gh` once when the cache is empty, and again on `⌘r`.
- The PRs modal shows the octodeck columns (checkout mark, PR, title, author) plus CI, status and the diff. The green `●` marks a PR whose branch has a linked worktree.
- `c` and `r` close the modal. They call `POST /api/prs/checkout`, then open the Rex session `{PR author}@{org}/{repo}/{branch}`. This is the label the worktree row gets.
- `t` opens a dialog that asks for the worktree name. `Enter` calls `POST /api/worktrees`, then opens the Rex session of the new branch.
- On a main line only `Enter` and `t` act. The other row keys do nothing.
- The selection starts on the first worktree row, not on the main line.
- The footer lists the keys of the PRs modal or of a main line while either is active.
