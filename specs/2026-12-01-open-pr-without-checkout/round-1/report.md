# Verify: 79ef798..37cda4b

- target: 79ef798..37cda4b
- repo: /Users/renato/Sources/octonato/jam-factory/open-pr-without-checkout
- branch: octonato/open-pr-without-checkout
- head: 37cda4b
- pr: none
- run: factory:octonato/jam-factory/open-pr-without-checkout/session-20261201-0723-f798b62/round-1/

## Reviewers

- jam:independent-reviewer: 758 changed lines
- superpowers:requesting-code-review: 758 changed lines

## Findings

### F1: In a browser, a PR page whose PR gains a worktree goes to an empty page
- severity: **should-fix**
- location: app/core/dashboard/dashboard.html:5812 (5812-5816)
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

`render()` always replaces a PR page whose PR has a worktree with `githubHash(holder)`. In a browser, `hasGithubItem` is false (dashboard.html:2547), so that route has no GitHub item. The user sees a worktree card, a bar with only `Terminal`, no current item and an empty pane. The sibling `opensOnGithub` (dashboard.html:2551) checks `hasGithubItem` before it goes to the GitHub item.

**Evidence:** Both reviewers ran a probe: `prPageApp()` in browser mode, push `fixLogin` into the repos, then poll. The hash becomes `#/github/%2Fs%2Fakka%2Fsdk%2Ffix-login`. `currentBarLinks` is `[]`, the bar holds only `▣ Terminal`, and `github-view` is `""`. `renderGithubTab` returns at once without a GitHub item (dashboard.html:2741). A common trigger: in a browser, press `c` on the PR page, then the browser's Back button. The test at app/core/dashboard/dashboard.test.cjs:5597 runs in browser mode and asserts this empty page.

**Suggested fix:** Go to `hasGithubItem(holder) ? githubHash(holder) : worktreeHash(holder)`. Make the browser test at dashboard.test.cjs:5597 expect the worktree hash. Add an app variant that expects the GitHub item.

### F2: A back key from the PR page drops the PRs page filter
- severity: **should-fix**
- location: app/core/dashboard/dashboard.html:6160 (6160-6168)
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

Enter on a filtered PRs page now opens the PR page, and a back key then lands on an unfiltered list. `render()` clears `prFilter` on every route but `prs` (dashboard.html:5829). `prPageKey` restores only `selectedItem`, and the `pr` branch of `recordPageOrigin` (dashboard.html:5866) records no filter. Before this change, Enter opened the worktree page, and `leavePage` (dashboard.html:6106) restored the filter. The test "back from a page entered from a PRs page restores its selection and filter" (dashboard.test.cjs:5402) sets that convention.

**Evidence:** Probe: `checkoutApp()`, type `fix` in the filter, ArrowDown, Enter, then Escape. The hash is `#/prs/%2Fs%2Fakka%2Fsdk%2Fmain`, `prFilter` is `""` and the field is `""`. The same steps through a PR that a worktree holds keep `fix`. PR page, then `c`, then a back key on the worktree page also gives `prFilter` `""`.

**Suggested fix:** Keep the PRs page filter with the PR page as its origin when Enter leaves the PRs page. Restore it in `prPageKey`, and carry it in the `pr` branch of `recordPageOrigin`. Extend the test at dashboard.test.cjs:5644 to type a filter first, and cover PR page, `c`, then back.

### F3: ⌘= and ⌘- on the PR page change the board font, not the GitHub view
- severity: **should-fix**
- location: app/core/dashboard/dashboard.html:6605
- source: **jam:independent-reviewer**

`stepTextSize` zooms the GitHub view only on `home` and `github` routes. The new `pr` route falls through to `stepFontSize`. In the app, the PR page shows the PR in the GitHub view. The "Everywhere" row "Make the text of the shown tab bigger or smaller" (dashboard.html:1443) so acts on the wrong thing there.

**Evidence:** Probe: `prPageApp(…, async () => {})` in app mode, then `stepTextSize(1)`. `githubZoom` stays at 1, and `fontSize` goes from 18 to 19.

**Suggested fix:** Add `kind === 'pr'` to the `stepGithubZoom` branch of `stepTextSize`. `showGithubView` already sends `githubZoom` for the PR page target. Add a test.

### F4: The standalone PR window scope test does not test scope
- severity: **should-fix**
- location: app/core/dashboard/dashboard.test.cjs:5777
- source: **jam:independent-reviewer**

"a standalone PR window keeps the new worktree in scope after check out" passes even when the new worktree is out of scope. `openWorktree` renders, which sets `shownHash` to the worktree hash before the test sends `hashchange`. The out-of-scope restore in `onHashChange` (dashboard.html:5966) then writes the same hash. The requirement "a standalone window opened on a PR page keeps working after the check out" has no real evidence.

**Evidence:** Mutation: make the `pr` branch of `standaloneWorktrees` (dashboard.html:5895, 5895-5900) `return []`. All 442 tests still pass. Under that mutation, `inScope` is false for the new worktree and its GitHub item. Going to the GitHub item in the standalone PR window bounces back to `#/worktree/…`.

**Suggested fix:** After the check out, assert `scoped(app, githubHashOf(fixLogin.path))` and `scoped(app, worktreeHashOf(fixLogin.path))`. Or `navigate` to the GitHub item of the new worktree and assert that the hash stays there.

### F5: The PR page shows `loading…` with no end when the fresh PR list fails
- severity: **nit**
- location: app/core/dashboard/dashboard.html:3243
- source: **jam:independent-reviewer**

`missingPrHtml` shows `loading…` until `worktreePrs.fresh` holds. `showWorktreePrs` (dashboard.html:1946) drops error replies, so `fresh` never turns true. When the cache lacks the PR and `api/prs` fails, the card stays at `loading…` until the user leaves the page. The PRs page shows the error in the same case (dashboard.html:3098). Probe: a fresh reply `{ error: 'gh: not logged in', prs: [] }` leaves the card at `loading…`.

**Suggested fix:** Keep the error of the fresh reply in `worktreePrs`, and show it in `missingPrHtml` in place of `loading…`.

### F6: ⌘ click on the PR page's bar item opens no new window
- severity: **nit**
- location: app/core/dashboard/dashboard.html:3269
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

`buildPrPage` attaches no `onRowClick` listener to `#pr-page-bar`. `buildWorktreePage` attaches one to `#worktree-bar` (dashboard.html:2659). The "Everywhere" row (dashboard.html:1438) says "⌘ click: Open a row or bar item in a new window", but ⌘ click on the PR page's GitHub item opens none.

**Suggested fix:** Add `$('pr-page-bar').addEventListener('click', onRowClick)` in `buildPrPage`.

### F7: The glossary entries for Bar and GitHub item no longer fit the PR page
- severity: **nit**
- location: GLOSSARY.md:46
- source: **superpowers:requesting-code-review**

GLOSSARY.md defines "Bar" as "The row under the worktree card" and "GitHub item" (GLOSSARY.md:48) as "The bar item that shows the worktree's PR…". The new "PR page" entry (GLOSSARY.md:40) gives the PR page a GitHub item with no worktree. AGENTS.md asks to update an entry when a change shifts the meaning of a term the glossary defines.

**Suggested fix:** Widen both entries to cover the bar and the GitHub item of the PR page.

## Dropped

- F8: The commit message of e26a29d claims `c`, the check-out button and Enter, which arrive in later commits: fails rule 4: it names no failure in the code, and it only matters if the commits are not squashed.

## Open questions

- Q1: `failPrView` drops a late show failure from an earlier PR page by object identity. No test covers that guard, and the mutation that removes it survives. Is a guard test wanted, as for `failGithubView`?
- Q2 (F1): In a browser, should a PR page whose PR gains a worktree go to that worktree's Terminal item, or stay on the PR page with a link to the worktree?
