# Verify: 67aafce..51af4f6

- target: 67aafce..51af4f6
- repo: /Users/renato/Sources/octonato/jam-factory/pr-page-layout
- branch: octonato/pr-page-layout
- head: 51af4f6
- pr: none
- run: factory:octonato/jam-factory/pr-page-layout/session-20261207-1914-b5e29e1/round-1/

## Reviewers

- jam:independent-reviewer: 482 changed lines (300 or more, so both base reviewers ran).
- requesting-code-review: 482 changed lines (300 or more, so both base reviewers ran).

## Findings

### F1: `c` on a PR that a temp worktree holds opens a dead worktree page
- severity: **should-fix**
- location: app/core/dashboard/dashboard.html:1881
- source: **jam:independent-reviewer, requesting-code-review**

`loadRepos` now drops temp worktrees from `reposState`, but the server still lists them. So `prWorktree` (dashboard.html:2966) treats the PR as not checked out, and `c` posts `api/prs/checkout`. The server finds the temp worktree on the branch and returns its path (app/core/src/server/prs.rs:596 (596-603)). `runPrAction` (dashboard.html:5933) then opens `#/worktree/<temp path>`, and `findWorktree` returns null there. Before the change, `c` opened the worktree page. The `r`, `e` and `i` keys and the PR page's Check out button also go through `prCheckout`, so they open the hidden worktree.

**Evidence:** The independent reviewer added a probe test at 51af4f6. Setup: `prPageRepos` plus `{ path: '/private/tmp/claude-502/agent', branch: 'alice/fix-login' }`. Steps: press ArrowDown, press `c`, and answer the checkout with the temp path, as prs.rs:601 does. Output:
```
PROBE posts ["api/prs/checkout?path=%2Fs%2Facme%2Fsdk%2Fmain&number=12"]
PROBE hash #/worktree/%2Fprivate%2Ftmp%2Fclaude-502%2Fagent
PROBE page not a configured worktree
```
requesting-code-review got the same result with `/private/tmp/claude-502/x`. The page HTML was `<div class="column"><p><span class="empty">not a configured worktree</span></p></div>`. The test at app/core/dashboard/dashboard.test.cjs:4610 sets up this exact state but checks only the row.

**Suggested fix:** Use one rule for temp worktrees on both sides. Make the server's `checkout` skip temp worktrees, or keep them in `reposState` for lookups and filter only where rows and counts render, or tell the user when the checkout returns a path the board hides. Then extend the test at dashboard.test.cjs:4610 to press `c`. See Q3.

### F2: No test pins the right-aligned cells of a PR row
- severity: **should-fix**
- location: app/core/dashboard/dashboard.html:3099
- source: **jam:independent-reviewer, requesting-code-review**

The PR row now right-aligns its author cell (dashboard.html:3099) and its CI cell (dashboard.html:3102) through the `end` class, not by position. No test asserts which PR row cells carry `end`. The test at dashboard.test.cjs:4604 checks only the CSS rule. Only the worktree row markup is asserted (dashboard.test.cjs:5557).

**Evidence:** Mutation by the independent reviewer: change `<span class="label end">${ci} · ${review}</span>` at dashboard.html:3102 to `<span class="label">`. The CI and review states then leave the right edge. `node --test app/core/dashboard/dashboard.test.cjs` reports 521 pass, 0 fail. requesting-code-review removed `end` from both PR row spans: all 523 tests still passed.

**Suggested fix:** Add a body markup assertion for a PR row with a worktree and one without, like the worktree row test at dashboard.test.cjs:5557.

### F3: A tile bell can count a notification that no row shows and nobody can dismiss
- severity: **nit**
- location: app/core/dashboard/dashboard.html:2122
- source: **requesting-code-review**

`repoNotificationCount` counts every notification of the repo, including those of temp worktrees, which the board now hides. The repo tile then shows the bell, but no PR row or worktree row carries it. The temp worktree page has no card, and `worktreeKey` returns false for an unlisted path (dashboard.html:6429), so `x` cannot dismiss it. A probe with a notification on a temp worktree showed the tile bell next to "0 worktrees".

**Suggested fix:** Skip notifications whose `worktree` passes `isTempWorktree`, or settle it with the same rule as F1. See Q3.

### F5: The README still describes the red dot
- severity: **nit**
- location: README.md:260
- source: **jam:independent-reviewer, requesting-code-review**

README.md:260 still says "a red dot shows on the repo tile, the PR row and the worktree card". It also says "click the dot button on the worktree card". The change replaces the dot with the reviewed chip and the orange bell. README.md:202 says the pop-up lists each checkout "with its linked worktrees", but temp worktrees no longer show. A user who reads the README looks for a dot that no longer exists.

**Suggested fix:** Rewrite README.md:260 around the reviewed chip and the bell. Say at README.md:202 that worktrees in temp folders do not show.

## Dropped

- F4: The bell mark hides the `to review` chip (app/core/dashboard/dashboard.html:3055, from requesting-code-review and a question in independent-review.md): fails rule 4: the comment on `prChips` (dashboard.html:3053) states this order on purpose: the reviewed chip, else the bell mark, else the `to review` chip. A PR with a notification, no board review and a review request loses its `to review` chip until the user dismisses. Only the author can say whether that is wrong. See Q1.

## Open questions

- Q1 (F4): Should a PR with a notification, no board review and a pending review request keep its `to review` chip next to the bell mark? Before the change, both the chip and the red dot showed.
- Q2: The worktree card shows two bells while its worktree has a notification: one in the chips and one on the dismiss button. Is the duplicate bell wanted? The test `a successful submission refreshes the API status…` asserts the bell mark on the card.
- Q3 (F1, F3): Where should the board hide temp worktrees? Options: hide them on the server too, keep them in `reposState` for lookups and filter only at the display sites, or refuse the checkout with a message. The answer decides the fix for F1 and F3.
