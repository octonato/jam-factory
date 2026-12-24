# Request: session-20261224-1750-c76cb01

- source: description

add a checkout indicator when we checkout a PR 
as of today, I have no indication is something is running in the background

add something like a spinner between the PR number and the title

## Assumptions

- The spinner shows in the PRs tab of pane 3 of the TUI, for a checkout with `c` or `r`.
- While a PR's checkout runs, `c` and `r` do nothing on that PR.
- The spinner takes the place of the new PR mark `▲` while it shows.
- The spinner stops when the checkout and the opening of its Rex session end, whether they succeed or fail.
