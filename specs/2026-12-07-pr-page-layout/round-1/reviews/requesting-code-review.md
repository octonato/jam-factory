## Review: 67aafce..51af4f6 (PRs page row layout, bell, reviewed chip)

I reviewed the whole diff in one pass. The dashboard suite passes: 520/520 (`node --test app/core/dashboard/dashboard.test.cjs`). I ran probes and one mutation in a scratch copy under $TMPDIR. The checkout was not touched.

### Strengths
- Explicit `.end` and `.path` classes replace the positional `.row.pr .body > :nth-child(even)` rule (app/core/dashboard/dashboard.html:242-243). The grid no longer depends on child order, so an optional path line is safe to insert.
- The temp-folder filter runs at one point, `loadRepos` (dashboard.html:1878). It covers the PRs page, the tile worktree count and the jump pop-up. One test checks all four prefixes at all three sites (app/core/dashboard/dashboard.test.cjs:4791).
- `prChips` is now shared by the PR row, the worktree card and the PR page card. This removes the duplicate chip logic that `worktreePrHtml` had.
- Hover texts are unchanged. The old dot and check CSS, `NOTIFY_DOT`, `ACTION_ICONS.dismiss`, `PR_CHECKOUT_TITLE` and `prActions` are all gone, and grep finds no references left.
- The tests cover the full chip cycle: green, then orange on activity, then green after dismiss, on both pages. They also cover the bell mark without a board review, row clicks, and a click during a refresh posting nothing.
- `GLOSSARY.md` replaces "Notification dot" with "Reviewed chip" and "Notification bell". Both entries follow the `AGENTS.md` format.

### Issues

#### Critical (Must Fix)
None.

#### Important (Should Fix)

1. **`c` on a PR whose branch a temp worktree holds leads to a "not a configured worktree" page.** Locations: dashboard.html:1881, and `prCheckout`/`runPrAction` at dashboard.html:5828 and :5933.
   - **Cause:** the client drops temp worktrees from `reposState`, so `prWorktree` treats the PR as not checked out. The server does not filter them. Its checkout finds the linked worktree on the branch and returns its path (app/core/src/server/prs.rs:596-603).
   - **What happens:** the board navigates to `#/worktree/<temp path>`. `findWorktree` returns null there, so the page shows only the message.
   - **Evidence (probe):** a PR 12 branch is held by `/private/tmp/claude-502/x`. I pressed ArrowDown, then `c`, and answered the checkout with that path. The hash became `#/worktree/%2Fprivate%2Ftmp%2Fclaude-502%2Fx`. The page HTML was `<div class="column"><p><span class="empty">not a configured worktree</span></p></div>`.
   - **Other paths hit the same thing:** the PR page's Check out opens a shell there, and `r`/`e`/`i` open the hidden worktree.
   - The test at dashboard.test.cjs:4610 sets up exactly this state but checks only the row.
   - **Frequency:** low, since an agent has to check out a PR branch under a temp folder. Before this change, `c` worked in this case.
   - **Fix, one of:**
     - Tell the user when the checkout returns a path the board hides.
     - Make the server's checkout lookup skip temp worktrees, so git reports the conflict.
     - Filter only at the display sites and keep the full list for lookups.

2. **No test checks the right-aligned cells of a PR row.** The layout now depends on `class="label end"` on the author cell and the CI cell (dashboard.html:3099 and :3102).
   - Test 4604 checks only that the CSS rule exists. Only the worktree row's markup is asserted (test 5557).
   - **Mutation:** I removed `end` from both PR-row spans and all tests still passed (523 including my probes).
   - So nothing proves that "a PR row without a worktree keeps its old layout".
   - **Fix:** add a body-markup assertion for a PR row with and without a worktree, like the one in test 5557.

#### Minor (Nice to Have)

3. **README.md is stale.**
   - README.md:260 still says "a red dot shows on the repo tile, the PR row and the worktree card" and "click the dot button on the worktree card". It is now an orange bell, and the reviewed state is a chip.
   - README.md:202 says the pop-up lists each checkout "with its linked worktrees". Temp ones are now hidden.

4. **The bell mark hides "to review".** In `prChips` (dashboard.html:3055) the order is: reviewed chip, else bell, else to review. So a PR with `reviewRequested`, a notification and no posted board review loses its "to review" chip until the user dismisses.
   - **Probe:** PR 12 rendered `pr-mark notify` and no `to-review`.
   - Before the change, both the chip and the red dot showed.
   - **Fix:** in the not-reviewed branch, push the bell and also the to-review chip.

5. **A tile bell can count a PR that no row shows and nobody can dismiss.** `repoNotificationCount` (dashboard.html:2122) counts notifications from temp worktrees.
   - **Probe:** with a notification on a temp worktree, the tile showed `pr-mark notify` and "0 worktrees".
   - No row carries it. The temp worktree page has no card, and `worktreeKey` returns false for unlisted paths (dashboard.html:6429), so `x` cannot dismiss it.
   - **Trigger:** rare, since it needs a review session in a temp worktree.
   - **Fix:** skip notifications whose `worktree` is a temp path.

### Recommendations
- Issues 1 and 5, and the worktree-page effect in "Declined to judge" below, share one cause: filtering at load hides temp worktrees from lookups as well as from display. Deciding where the filter belongs fixes all three.
- Question: should `GLOSSARY.md` define "agent worktree"? The board now hides this kind of worktree. `AGENTS.md` says to skip factory internals such as agents, so I did not count it as a finding.
- Question: should a PR row without a worktree grow a temporary state line during `u` (refresh)? The old layout kept "· refreshing…" inline. Test 4610's neighbour (the checkout/refresh test) shows this is intended.

### Declined to judge
- Sessions and terminal tabs in temp worktrees no longer count on tiles, because `repoPaths` uses the filtered list. This fits "show nowhere".
- A session in a temp worktree, opened from a direct link, now shows "not a configured worktree" in its card. The trigger is very rare; it shares a cause with issue 1.
- The checkout and refresh state text is now green like the path. The spec says nothing about its color.
- The worktree card now shows "to review", because `prChips` is shared. The spec is silent, and the card is meant to be the row "as the PRs page shows it".
- The worktree card shows two bells when notified: one in the chip or mark, one on the dismiss button. This follows the spec's wording for the chip on the card.
- Notifications match by worktree, not by PR number. This predates the change.
- The PR page card never shows the reviewed chip (worktree `undefined`). This predates the change.
- Only the four listed prefixes count as temp folders (for example, `/var/tmp/` does not). The spec lists exactly four.
- Comment style: the target repo has no comment rules, only the glossary rules in `AGENTS.md`.

### Assessment

**Ready to merge?** With fixes

**Reasoning:** The layout, chip, bell and click behaviour match the spec, and the tests are thorough. Fix two things first: the temp-worktree filter sends `c` to a dead page when a temp worktree holds the PR branch, and no test checks the PR row's right-aligned cells.
