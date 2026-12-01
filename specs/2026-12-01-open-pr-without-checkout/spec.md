# Open a PR without checking it out

## Problem

On the PRs page, every way to open a PR checks it out first. Enter, `c`, `r`, `e`, `i`, the row's worktree icon and ⌘-click all call `POST /api/prs/checkout`. That call runs `git worktree add` and `gh pr checkout`.

Often I only want to read the PR on GitHub first. I decide later whether to check it out. Today that leaves a worktree on disk for every PR I only read.

## Goal

Open a PR on a new **PR page** that creates nothing on disk. Check the PR out from that page with a key and a button. After check out, land in a new shell tab of the new worktree, ready to work.

## Behaviour

### PR page

- A new page for one open PR of one main checkout. Its route is `#/pr/<main path>/<number>`.
- Opening it creates nothing on disk and calls no check out.
- The card shows the PR row, as the PRs page and the worktree card show it.
- The bar holds one item, the GitHub item. It shows the PR's GitHub page from `pr.url`.
- In a browser, without the native GitHub view, the page shows the card and a link to the PR.
- If the PR list of the main checkout has no PR with that number, for example because it was merged or closed, the page says so and offers no check out.
- If a worktree holds the PR's branch, the page replaces its route with that worktree's GitHub item, `#/github/<worktree path>`. This covers a check out made elsewhere, seen on the next repo reload.

### Opening it from the PRs page

For a PR that no worktree holds:

- Enter opens its PR page. This includes Enter from the filter field.
- ⌘-click opens its PR page in its own window.
- `c`, `r`, `e`, `i` and the row's worktree icon keep checking out, as today.

For a PR that a worktree holds, Enter and ⌘-click keep today's behaviour: they go to that worktree's page.

### Checking out from the PR page

- Press `c`, or click the card's new **Check out (c)** button.
- The page runs the existing check out, `POST /api/prs/checkout`, with the "checking out…" state.
- On success, the page goes to `#/worktree/<folder>` with the Terminal item selected, and opens a new shell tab there.
- On failure, the page stays and shows the error, as the PRs page does.
- A second key during a check out sends nothing, as on the PRs page.

### Other keys on the PR page

- `o` opens the PR in the browser, through `POST /api/prs/open`.
- `u` refreshes the PR row, through `GET /api/prs/view`.
- Back keys return to the PRs page of the main checkout.

### Standalone window

- A window opened on a PR page has the PR page as its root.
- Its scope covers the worktree that holds the PR's branch, once one exists. After check out, the window moves to that worktree's page and stays in scope.
- Its title names the PR.

## Design

The change is UI only:

- `app/core/dashboard/dashboard.html`
- `app/core/dashboard/dashboard.test.cjs`
- `GLOSSARY.md`

The server and the Tauri app stay as they are.

### Route and data

- `parseRoute` reads `#/pr/<main path>/<number>` as `{ kind: 'pr', path, number }`. A `prHash(path, number)` helper builds it.
- The PR page loads the PR list of its main checkout the same way the PRs page does, and finds the PR by number.
- On each render, `prWorktree` decides whether a worktree holds the PR. If one does, the route is replaced with `githubHash(worktree path)`.

### GitHub view

- `githubTarget` returns a PR view on the PR page. Its key is `pr:<main path>#<number>` and its URL is `pr.url`.

### Check out

- `c` and the card button call the existing `prCheckout(path, pr)`.
- On success, they call `openWorktree(folder, 'shell')`.
- `standaloneWorktrees` returns, for a `pr` root, the path of the worktree that `prWorktree` finds, or none.
- `standaloneTitle` returns a title for a `pr` root built from the PR's number and title.

### Keys and buttons

- A new `PR_PAGE_KEYS` table maps `c`, `o` and `u`.
- A new **PR page** section in `SHORTCUTS` lists them.
- The card's actions add a check-out button with the title `Check out (c)`.
- On the PRs page, Enter and ⌘-click on a PR that no worktree holds go to the PR page. `PR_KEYS.c` stays the check out.

## Testing

Node tests in `app/core/dashboard/dashboard.test.cjs`:

- Enter on a PR without a worktree opens its PR page and posts nothing.
- Enter in the filter field does the same.
- ⌘-click on a PR without a worktree opens a window on its PR page and posts nothing.
- Enter and ⌘-click on a PR with a worktree still go to its worktree page.
- `c` on the PRs page still checks out.
- `c` on the PR page checks out, goes to the worktree page and opens a shell tab.
- The check-out button on the PR page does the same.
- A failed check out keeps the PR page and shows the error.
- A second key during a check out sends nothing.
- `o` and `u` on the PR page post to the open route and refresh the row.
- A PR page whose PR is missing from the list shows the message and offers no check out.
- A PR page whose PR gains a worktree replaces its route with that worktree's GitHub item.
- A standalone window on a PR page keeps the new worktree in scope after check out.
- The shortcuts-table test covers `PR_PAGE_KEYS`.

`just test` in `app/` runs them. `just check` must pass.

## Glossary

Add under **Jam Board**:

**PR page**: The page of one open PR that no worktree holds. It shows the PR's card and its GitHub item, and checks the PR out.

## Out of scope

- The GitHub pop-up's "Check out PR #N" row.
- The jump pop-up.
- Listing PR pages on the Terminals page.
