# Deferred: session-20261201-0723-f798b62

### E1: The PR page shows `loading…` with no end when the fresh PR list fails
- round: 1 (F5)
- location: app/core/dashboard/dashboard.html:3243
- issue: none

`missingPrHtml` shows `loading…` until `worktreePrs.fresh` holds. `showWorktreePrs` drops error replies, so `fresh` never turns true. When the cache lacks the PR and `api/prs` fails, the card stays at `loading…` until the user leaves the page. The PRs page shows the error in the same case.

**Suggested fix:** Keep the error of the fresh reply in `worktreePrs`, and show it in `missingPrHtml` in place of `loading…`.

### E2: ⌘ click on the PR page's bar item opens no new window
- round: 1 (F6)
- location: app/core/dashboard/dashboard.html:3269
- issue: none

`buildPrPage` attaches no `onRowClick` listener to `#pr-page-bar`. `buildWorktreePage` attaches one to `#worktree-bar`. The "Everywhere" row says "⌘ click: Open a row or bar item in a new window", but ⌘ click on the PR page's GitHub item opens none.

**Suggested fix:** Add `$('pr-page-bar').addEventListener('click', onRowClick)` in `buildPrPage`.

### E3: The glossary entries for Bar and GitHub item no longer fit the PR page
- round: 1 (F7)
- location: GLOSSARY.md:46
- issue: none

GLOSSARY.md defines "Bar" as "The row under the worktree card" and "GitHub item" as "The bar item that shows the worktree's PR…". The new "PR page" entry gives the PR page a GitHub item with no worktree. AGENTS.md asks to update an entry when a change shifts the meaning of a term the glossary defines.

**Suggested fix:** Widen both entries to cover the bar and the GitHub item of the PR page.

### E4: No test covers the `failPrView` guard
- round: 1 (Q1)
- location: app/core/dashboard/dashboard.html (`failPrView`)
- issue: none

`failPrView` drops a late show failure from an earlier PR page by object identity. No test covers that guard, and the mutation that removes it survives. Is a guard test wanted, as for `failGithubView`?

**Suggested fix:** Add a test where a show failure of an earlier PR page lands after a later PR page shows, and assert the later page keeps no error.

### E5: Where a browser PR page goes once its PR gains a worktree
- round: 1 (Q2)
- location: app/core/dashboard/dashboard.html:5812
- issue: none

In a browser, should a PR page whose PR gains a worktree go to that worktree's Terminal item, or stay on the PR page with a link to the worktree? T4 sends it to the Terminal item.

**Suggested fix:** Confirm the Terminal item, or change T4's target.
