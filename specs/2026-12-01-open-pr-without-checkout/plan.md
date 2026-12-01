# PR page Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Open a PR on a new PR page that creates nothing on disk, and check it out from there into a new shell tab.

**Architecture:** All changes live in the single-file board `app/core/dashboard/dashboard.html`. A new route `#/pr/<main path>/<number>` renders a page with the PR card and one GitHub item. It reuses the PR list loader of the worktree page (`loadWorktreePrs`), the existing check out (`prCheckout`), the native GitHub view (`view: 'worktree'` with a PR key) and `openWorktree(folder, 'shell')`. The server and the Tauri app do not change.

**Tech Stack:** Plain JS in one HTML file; tests with `node:test` in a `vm` sandbox (`app/core/dashboard/dashboard.test.cjs`).

**Spec:** `factory:octonato/jam-factory/open-pr-without-checkout/session-20261201-0723-f798b62/spec.md`

## Global Constraints

- Change only `app/core/dashboard/dashboard.html`, `app/core/dashboard/dashboard.test.cjs` and `GLOSSARY.md`.
- Route: `#/pr/<main path>/<number>`, encoded like the other routes (`encodeURIComponent(path)`).
- GitHub view key of a PR page: `pr:<main path>#<number>`, with `view: 'worktree'`.
- Check-out button title: `Check out (c)`.
- After check out from the PR page: `openWorktree(folder, 'shell')`.
- `PR_KEYS.c` stays the check out on the PRs page.
- Glossary entry, under **Jam Board**: `**PR page**: The page of one open PR that no worktree holds. It shows the PR's card and its GitHub item, and checks the PR out.`
- Comments follow `~/.claude/CLAUDE.md`: one sentence that states what the thing is or does.
- Run `just test` and `just check` in `app/`. Both must pass at the end of every task.

## Review Focus

1. The PR is merged or closed while its PR page shows, and `u` drops it: the page shows `PR #N is not open.` and `c` does nothing. (Task 1, Task 3)
2. The repos reload inside the page's own check out finds the new worktree: the page must not jump to the GitHub item before the shell tab opens. (Task 3)
3. The user leaves the PR page while its check out runs: no shell tab opens and the route does not change. (Task 3)
4. A standalone window rooted on a PR page: after check out the worktree page is in scope, and a back key there returns to the root. (Task 2, Task 3)
5. A PR page whose main checkout is not configured: the page shows the same reason as the PRs page and sends no request. (Task 1)

---

### Task 1: PR page route, card and GitHub item

**Files:**
- Modify: `app/core/dashboard/dashboard.html` — constants near `PR_ACTIONS` (~1354) and `PR_KEYS` (~1404), `SHORTCUTS` (~1426), `parseRoute` (~1958), `routeShowsGithub` / `githubTarget` (~2762-2774), `refreshPr` (~5389), `render` / `renderPage` (~5607-5652), `onKey` (~6206-6227)
- Modify: `GLOSSARY.md`
- Test: `app/core/dashboard/dashboard.test.cjs`

**Interfaces:**
- Produces:
  - `prHash(path: string, number: number): string` returns `#/pr/${encodeURIComponent(path)}/${number}`.
  - `parseRoute('#/pr/<path>/<n>')` returns `{ kind: 'pr', path, number }` with `number` a positive integer. A non-integer number falls through to the session route, as other malformed routes do.
  - `prPagePr(route): object | undefined` returns the PR of `route` from `worktreePrs` when `worktreePrs.path === route.path`.
  - `prPageView = { path, number, el, card, bar }`, the shown PR page.
  - `PR_PAGE_ACTIONS` and `PR_PAGE_KEYS = { o: 'github', u: 'refresh' }`. Task 3 adds `c`.
  - `prPageKey(key: string, route): boolean`, the key handler of the PR page.
  - `onPrPageCardAction(event)`, the card click handler.
  - `renderPrPage(route)`.

- [ ] **Step 1: Write the failing tests**

Add a `prPageApp(repos = plain(prPageRepos), hash = prHash(sdkMain, 12), tauri = undefined)` helper modelled on `checkoutApp`. It records POSTs and invokes, answers `api/prs/cached` with 404 and `api/prs?path=` with `prsJson(prList)()`, and `api/prs/view?` with pending promises.

Tests:

- `parseRoute reads a PR page route`: `parseRoute(prHash('/a b', 12))` deep-equals `{ kind: 'pr', path: '/a b', number: 12 }`.
- `a PR page shows the PR card and only the GitHub item`: the page HTML holds `#12` and the PR title, one `bar-item` with `GitHub`, no `Terminal` item, and `posts` is `[]`.
- `a PR page in the app shows the PR in the GitHub view`: with a Tauri invoke stub, the invokes include `['github_view_show', { view: 'worktree', path: 'pr:/s/akka/sdk/main#12', url: <pr 12 url>, ... }]`.
- `a PR page in a browser links to the PR`: the page holds `<a` with `href="<pr 12 url>"` and `target="_blank"`. No invoke.
- `a PR page whose PR is not open says so`: on `prHash(sdkMain, 99)`, after the fresh list lands, the page text holds `PR #99 is not open.`. Before it lands, it holds `loading…`.
- `a PR page of an unconfigured checkout shows the reason`: on `prHash('/nowhere', 12)`, the page holds `not a configured repo` and `fetches` hold no `api/prs` call.
- `a PR page whose PR gains a worktree shows its GitHub item`: push `fixLogin` to the repos, poll, settle. `location.hash` equals `githubHashOf(fixLogin.path)`.
- `o on a PR page posts to the PR open route`: `posts` equals `['api/prs/open?path=%2Fs%2Fakka%2Fsdk%2Fmain&number=12']`. The hash stays.
- `u on a PR page refreshes the PR card`: answer the view with a new title. The card shows it. Answer a second `u` with `{ pr: null }`. The page shows `PR #12 is not open.`.
- `l, Escape and Cmd+[ on a PR page return to the PRs page with the PR selected`: for each key, the hash becomes `prsHashOf(sdkMain)` and `selectedItem` is `12`.
- The shortcuts-table test (~1228) also iterates `PR_PAGE_KEYS`.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `node --test core/dashboard/dashboard.test.cjs` in `app/`.
Expected: the new tests FAIL (`prHash is not defined` or route mismatch).

- [ ] **Step 3: Implement the PR page**

- `parseRoute`: three segments with `segments[0] === 'pr'` and `segments[2]` matching `/^[1-9]\d*$/`.
- `render`: keep `worktreePrs` while `route.kind === 'pr'`. Before `renderPage`, when `route.kind === 'pr'` and `prPageHolder(route)` returns a worktree path, call `location.replace(githubHash(path))` and re-parse the route, as `opensOnGithub` does.
- `prPageHolder(route): string | null` returns the path of `prWorktree(repo, pr)` for the route's repo and PR, or null. Task 3 extends it.
- `renderPage`: route `pr` to `renderPrPage(route)`.
- `renderPrPage(route)`:
  - No repo: write `missingRepoHtml()` as `renderPrsPage` does, and return.
  - Call `loadWorktreePrs(route.path)` when `worktreePrs?.path !== route.path`.
  - Build the page once per `path` and `number`: card `#pr-page-card`, bar `#pr-page-bar`, viewer `#github-view`. Wire `onPrPageCardAction` on the card.
  - Card: the PR row as `worktreePrHtml` draws it, but with `prMarker(repo, pr, undefined)`, `prChips(pr)` and `actionButtons(PR_PAGE_ACTIONS)`.
  - PR unknown: `loading…` until `worktreePrs.fresh`, then `PR #${number} is not open.` in place of the card. No GitHub view.
  - Bar: one current `bar-item` with the GitHub icon and `GitHub`, linking to `prHash(path, number)`.
  - In the app, write the view error or `''` into `#github-view` and call `showGithubView()`. In a browser, write `<a href="${pr.url}" target="_blank" rel="noopener">Open PR #${number} on GitHub</a>`.
- `PR_PAGE_ACTIONS`: `{ action: 'github', title: 'Open on GitHub (o)' }` and `{ action: 'refresh', title: 'Refresh PR (u)' }`, with the icons of `PR_ACTIONS`.
- `routeShowsGithub`: also true for `route.kind === 'pr'` in the app.
- `githubTarget`: when the PR page shows with a known PR and no view error, return `{ view: 'worktree', path: \`pr:${path}#${number}\`, url: pr.url, fail: failPrView }`. `failPrView(err)` stores the error for that page and renders, as `failHomeView` does. Leaving the page drops the error.
- `refreshPr`: also replace or drop the PR in `worktreePrs.prs` when `worktreePrs?.path === path`.
- `prPageKey(key, route)`: back keys go to `backTarget(prsHash(route.path))` with `selectedItem = route.number`, unless the target is null. `PR_PAGE_KEYS` run `runPrAction(route.path, pr, action)` when the PR is known.
- `onKey`: route `pr` to `prPageKey`.
- `onPrPageCardAction`: run `runPrAction` for the clicked `data-action`.
- `SHORTCUTS`: add a `PR page` section after `PRs page`: `l, Esc, ⌘[` → `Go back`, `o` → `Open the PR on GitHub`, `u` → `Refresh the PR`.
- `GLOSSARY.md`: add the **PR page** entry after **PRs page**.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `just test` then `just check` in `app/`.
Expected: all PASS.

- [ ] **Step 5: Commit**

---

### Task 2: Open the PR page from the PRs page

**Files:**
- Modify: `app/core/dashboard/dashboard.html` — `PR_KEYS` (~1404), `SHORTCUTS` PRs page rows (~1536-1537), `runPrAction` (~5418), `isRoot` / `standaloneWorktrees` / `inScope` / `standaloneTitle` (~5670-5732)
- Test: `app/core/dashboard/dashboard.test.cjs`

**Interfaces:**
- Consumes: `prHash`, `parseRoute` kind `pr`, `prPagePr` from Task 1.
- Produces: the `runPrAction` actions `page` and `window` that open the PR page when no worktree holds the PR.

- [ ] **Step 1: Write the failing tests**

- `Enter on a new PR opens its PR page and posts nothing`: `checkoutApp()`, `ArrowDown`, `Enter`. The hash equals `prHash(sdkMain, 12)`. `posts` is `[]`.
- `Enter in the filter field opens the PR page of the selected PR`: update the test at ~4841. After `Enter` in the field, the hash equals `prHash(sdkMain, 12)`.
- `Cmd+click on a new PR opens its PR page in a new app window`: replace the test at ~5260. `opened` equals `[prHash(sdkMain, 12)]`, `posts` is `[]` and the hash stays on the PRs page.
- `c on a checked-out PR goes to its worktree page` (~5092) still passes for `c` and `Enter`.
- `Cmd+click on a checked-out PR opens its worktree page in a new app window` (~5246) still passes.
- `c on a new PR checks it out, reloads the repos, then goes to the worktree page` (~5107) still passes.
- `a standalone PRs window may open a PR page of its checkout`: a standalone window on `prsHashOf(sdkMain)`. `Enter` on PR 12 moves the hash to `prHash(sdkMain, 12)`.
- `a standalone PR window names its repo and PR`: `titledApp(prHash(sdkMain, 12), ...)` records `['Jam · sdk #12 <pr 12 title>']`.
- `a standalone PR window keeps other pages out of scope`: navigating to `prsHashOf(sdkMain)` restores the PR page hash.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `node --test core/dashboard/dashboard.test.cjs` in `app/`.
Expected: the new and changed tests FAIL.

- [ ] **Step 3: Implement**

- `PR_KEYS.Enter = 'page'`.
- `runPrAction`, before the check out, when `findRepo(path)` has no `prWorktree` for the PR:
  - `page`: set `selectedItem = pr.number` and `location.hash = prHash(path, pr.number)`.
  - `window`: `openWindow(prHash(path, pr.number))`.
- `runPrAction`, when a worktree holds the PR, treats `page` as `worktree`. `window` keeps today's path.
- `isRoot`: a `pr` route also compares `number`.
- `inScope`: a `pr` route is in scope when the root is the `prs` page of the same `path`.
- `standaloneTitle`: for a `pr` root, `Jam · ${repo.repo} #${number} ${pr.title}`, or null while the repo or the PR is unknown.
- `SHORTCUTS` PRs page rows:
  - `c` → `Check out the PR and open its worktree page`
  - `Enter` → `Open the PR page, or the worktree page of a checked-out PR`
  - `⌘ click` → `Open the PR page in a new window, or the worktree page of a checked-out PR`

- [ ] **Step 4: Run the tests to verify they pass**

Run: `just test` then `just check` in `app/`.
Expected: all PASS.

- [ ] **Step 5: Commit**

---

### Task 3: Check out from the PR page into a shell tab

**Files:**
- Modify: `app/core/dashboard/dashboard.html` — `PR_PAGE_ACTIONS`, `PR_PAGE_KEYS`, `prPageHolder`, `SHORTCUTS` PR page section, `standaloneWorktrees` (~5677), `recordPageOrigin` (~5655)
- Test: `app/core/dashboard/dashboard.test.cjs`

**Interfaces:**
- Consumes: `prPageKey`, `onPrPageCardAction`, `prPageHolder`, `PR_PAGE_ACTIONS`, `PR_PAGE_KEYS` from Task 1; `prCheckout(path, pr)` and `openWorktree(path, program)` as they exist.
- Produces: `checkOutPrPage(path: string, pr: object): Promise<void>`, and the set `prPageCheckouts` of `prBusyKey` values whose check out the PR page runs.

- [ ] **Step 1: Write the failing tests**

Use `prPageApp` from Task 1 with `terminalStubs(app)`, and `finishCheckout`.

- `c on a PR page checks it out and opens a shell tab on the worktree page`: `c` → `posts` equals `[checkoutUrl(12)]` and the card shows `checking out…`. After `finishCheckout`, the hash equals `worktreeHashOf(fixLogin.path)`, one socket opens with `program=shell`, and `tabNames(app)` equals `['shell 1*']`.
- `the check-out button on a PR page does the same`: click the card button with `data-action="checkout"`. Same assertions.
- `the repos reload of the page's own check out does not show the GitHub item`: during `finishCheckout`, no recorded hash equals `githubHashOf(fixLogin.path)`.
- `a second key during a PR page check out sends nothing`: `c`, `c`, button click. `posts` equals `[checkoutUrl(12)]`.
- `a failed PR page check out keeps the page and tells the error`: answer the check out with a 409. The hash stays on the PR page. The modal text is `Could not check out PR #12: <body>`. `prBusy.size` is `0`.
- `leaving the PR page during its check out opens no tab`: `c`, then navigate to `prsHashOf(sdkMain)`, then `finishCheckout`. No socket opens. The hash stays on the PRs page.
- `c on a PR page whose PR is not open does nothing`: on `prHash(sdkMain, 99)`, `press(app, 'c')` returns false and `posts` is `[]`.
- `a standalone PR window keeps the new worktree in scope after check out`: a standalone window on `prHash(sdkMain, 12)`. After `c` and `finishCheckout`, the hash equals `worktreeHashOf(fixLogin.path)`. A back key there returns to `prHash(sdkMain, 12)`, which then shows `githubHashOf(fixLogin.path)`.
- `a back key on a worktree page entered from a PR page returns to the PRs page`: main window, `c` on the PR page, `finishCheckout`, then `l`. The hash equals `prsHashOf(sdkMain)` and `selectedItem` is `12`.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `node --test core/dashboard/dashboard.test.cjs` in `app/`.
Expected: the new tests FAIL.

- [ ] **Step 3: Implement**

- `PR_PAGE_ACTIONS`: prepend `{ action: 'checkout', title: 'Check out (c)', icon: ACTION_ICONS.worktree }`.
- `PR_PAGE_KEYS.c = 'checkout'`. `prPageKey` and `onPrPageCardAction` call `checkOutPrPage(path, pr)` for `checkout`.
- `checkOutPrPage(path, pr)`:
  - Return when `prBusy` holds the PR's key.
  - Add the key to `prPageCheckouts`, then `await prCheckout(path, pr)`.
  - Remove the key in every outcome.
  - When the folder is not null and `location.hash` still equals `prHash(path, pr.number)`, call `openWorktree(folder, 'shell')`.
  - Otherwise call `render()`.
- `prPageHolder`: return null while `prPageCheckouts` holds the PR's key.
- `standaloneWorktrees`: for a `pr` root, the path of `prWorktree(repo, pr)` when both are known, else `[]`.
- `recordPageOrigin`: when the shown route is a `pr` route, set the origin `hash` to `prsHash(shown.path)` and `selectedItem` to `shown.number`.
- `SHORTCUTS` PR page section: add `c` → `Check out the PR and open a shell in a tab`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `just test` then `just check` in `app/`.
Expected: all PASS.

- [ ] **Step 5: Commit**
