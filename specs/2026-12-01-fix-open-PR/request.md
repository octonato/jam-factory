# Request: session-20261201-1317-0efbe14

- source: description

in a branch page, if I click on a PR it is still check. 
cmd+click and Enter will open it withouth checking out. 

In previous round we add this feature, but missed to specify that clicking should also open the PR without checking out

## Assumptions

- "Branch page" is the PRs page of a main checkout.
- A plain click on a PR no worktree holds opens its PR page in the same window, as Enter does.
- A plain click on a PR that a worktree holds, and on a worktree row, still only selects the row.
- Cmd+click keeps its behaviour: a new window in the app, selection only in a browser.
