# Request: session-20261205-1651-b3f1fb8

- source: description

# Start a review from the worktree page

## Goal

Start a review on a worktree with one key. Today I open a Claude tab and type `/jam:review` by hand.

## Decisions

- `r` on the worktree page starts a review. The worktree card also gets a Review button that does the same.
- It opens a new Claude tab that runs `claude "/jam:review"` in the worktree. The tab runs through `terminalWrapper`, as every Jam Board terminal does.
- The tabs are named `review`, `review 2`, `review 3`, and so on. Each press opens a new tab. Earlier tabs stay open.
- The board then shows the new tab.
- It works on any worktree. `/jam:review` decides the kind of round: a review session for a PR, or a round on the branch's own build or vibe session.
- The shortcuts help and `README.md` list the new key.

## Open questions

- Does the main checkout get the key too, or only linked worktrees? 
  A: only worktrees
- Should the Review button show only when the branch has an open PR or a live session? Without either, `/jam:review` only tells me to open a PR. 
  A: No, the command to start a review should only be available on open PRs
- Does the tab number count the open tabs, or every tab opened so far? 
  A: open tabs
- Should the command pass a mode flag, such as `-a`? The default mode asks nothing except on a blocked session. 
  A: Pass nothing

Note, there were some open questions that I answered already
