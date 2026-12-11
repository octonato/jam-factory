NEEDS WORK

## Findings

1. **should-fix** — `app/core/dashboard/dashboard.html:1881` (with `prCheckout` at `dashboard.html:5828` and the server's `checkout` at `app/core/src/server/prs.rs:596` (596-603)).
   Only the client hides temp worktrees. The server still lists them, so the client and server disagree on whether a temp worktree holds a PR branch. `c` on such a PR now lands on a broken page.
   Before this change, the row showed the temp worktree, and `c` opened its page.
   Now `prWorktree` finds nothing, so `c` posts `api/prs/checkout`. The server finds the temp worktree in `main.worktrees` and returns its path. The client then goes to the worktree page of a path that `reposState` no longer lists.
   The PR page's Check out button and `r` take the same path through `prCheckout`.
   The new test `a temp worktree on a PR branch leaves the PR row without a path line` sets up this exact case, but it checks only the row.
   Evidence: I added a probe test in a throwaway worktree at 51af4f6. Setup: `prPageRepos` plus `{ path: '/private/tmp/claude-502/agent', branch: 'alice/fix-login' }`. Steps: press ArrowDown, then `c`, then answer the checkout with the temp path, as `prs.rs:601` does. Output:
   ```
   PROBE posts ["api/prs/checkout?path=%2Fs%2Facme%2Fsdk%2Fmain&number=12"]
   PROBE hash #/worktree/%2Fprivate%2Ftmp%2Fclaude-502%2Fagent
   PROBE page not a configured worktree
   ```
   The fix needs a choice: hide temp worktrees on the server too, refuse the checkout with a message, or open the hidden worktree anyway. Today's result is wrong under each of these choices.

2. **should-fix** — `dashboard.html:3091` (3091-3104), `prBodyHtml`.
   Right alignment of PR row cells now depends on the `end` class, not on position. No test pins which PR row cells carry `end`. A PR row without a worktree is meant to keep its old layout, and a slip here would go unnoticed. The worktree row has a structural test. The PR row tests check only the text and the `label path` cell.
   Evidence (mutation): in a throwaway worktree at 51af4f6, I changed `<span class="label end">${ci} · ${review}</span>` to `<span class="label">…`. That moves the CI and review states off the right edge. `node --test app/core/dashboard/dashboard.test.cjs`: 521 pass, 0 fail (520 suite tests plus my probe). Removing `end` from the author and line counts cell would also go unnoticed, since no test asserts it either.

3. **nit** — `README.md:260`.
   This change replaces the red dot with an orange bell, but the README still says "a red dot shows on the repo tile, the PR row and the worktree card". It also still says "click the dot button on the worktree card". A user who reads it will look for a dot that no longer exists.

## Questions

- `prChips` (`dashboard.html:3055`) shows the reviewed chip, else the bell mark, else the `to review` chip. A PR that has a notification, no board review and a pending review request now loses its `to review` chip. The spec only asks that the notification stay visible. Is dropping `to review` intended?
- `worktreePrHtml` (`dashboard.html:2410`) now uses `prChips`. For a notification without a board review, the worktree card shows two orange bells: the bell mark in the chips and the dismiss button. The test `a successful submission refreshes the API status…` asserts the bell mark on the card, so this looks deliberate. Please confirm that the duplicate bell is wanted.

## Verification

- Target: `67aafce..51af4f6` (branch `octonato/pr-page-layout` against `main`, 4 commits). I reviewed head 51af4f62b2c9d202b718967396d39d28bda2a842.
- I read the full diff of `GLOSSARY.md`, `app/core/dashboard/dashboard.html` and `app/core/dashboard/dashboard.test.cjs`, plus the surrounding code: `runPrAction`, `prCheckout`, `onPrListClick`, `renderWorktreePage`, `jumpRows`, the notification helpers and the server's `checkout`.
- I ran `node --test app/core/dashboard/dashboard.test.cjs` in a throwaway worktree at 51af4f6 under `$TMPDIR`: 520 pass, 0 fail. This is the repo's only JS test file.
- In the same throwaway worktree, I ran the probe test for finding 1 and the mutation for finding 2. Both results are quoted above. I then removed the worktree. I did not modify the checkout.
- Checked and found sound:
  - The temp filter covers all four prefixes, the tile count and the jump pop-up.
  - A click on a PR row or worktree row opens the right page, and Cmd+click still opens a new window.
  - `c` and `Enter` still map through `PR_KEYS` and `WIP_KEYS`, which do not depend on the removed icons.
  - The hover texts are unchanged.
  - No references to the removed `notify-dot`, `PR_CHECKOUT_TITLE` or `prActions` remain.
  - The new `.row .body > .path` and `.end` selectors touch only PR and worktree rows.
  - The changed test assertions follow the requested behaviour. I found none that was weakened without cause.
- Project rules: `AGENTS.md` asks that new terms go in `GLOSSARY.md`. `Reviewed chip` and `Notification bell` replace `Notification dot` there.
