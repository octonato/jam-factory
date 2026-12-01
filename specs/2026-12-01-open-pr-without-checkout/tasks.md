# Tasks: session-20261201-0723-f798b62

### T1: PR page route, card and GitHub item
- source: plan task 1
- status: done
- commit: .@e26a29d

Implement `### Task 1: PR page route, card and GitHub item` of `plan.md`, with its Global Constraints and Review Focus.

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

Step 1, the failing tests. Add a `prPageApp(repos = plain(prPageRepos), hash = prHash(sdkMain, 12), tauri = undefined)` helper modelled on `checkoutApp`. It records POSTs and invokes, answers `api/prs/cached` with 404 and `api/prs?path=` with `prsJson(prList)()`, and `api/prs/view?` with pending promises.

- `parseRoute reads a PR page route`: `parseRoute(prHash('/a b', 12))` deep-equals `{ kind: 'pr', path: '/a b', number: 12 }`.
- `a PR page shows the PR card and only the GitHub item`: the page HTML holds `#12` and the PR title, one `bar-item` with `GitHub`, no `Terminal` item, and `posts` is `[]`.
- `a PR page in the app shows the PR in the GitHub view`: with a Tauri invoke stub, the invokes include `['github_view_show', { view: 'worktree', path: 'pr:/s/akka/sdk/main#12', url: <pr 12 url>, ... }]`.
- `a PR page in a browser links to the PR`: the page holds `<a` with `href="<pr 12 url>"` and `target="_blank"`. No invoke.
- `a PR page whose PR is not open says so`: on `prHash(sdkMain, 99)`, after the fresh list lands, the page text holds `PR #99 is not open.`. Before it lands, it holds `loading…`.
- `a PR page of an unconfigured checkout shows the reason`: on `prHash('/nowhere', 12)`, the page holds `not a configured repo` and the fetches hold no `api/prs` call.
- `a PR page whose PR gains a worktree shows its GitHub item`: push `fixLogin` to the repos, poll, settle. `location.hash` equals `githubHashOf(fixLogin.path)`.
- `o on a PR page posts to the PR open route`: `posts` equals `['api/prs/open?path=%2Fs%2Fakka%2Fsdk%2Fmain&number=12']`. The hash stays.
- `u on a PR page refreshes the PR card`: answer the view with a new title. The card shows it. Answer a second `u` with `{ pr: null }`. The page shows `PR #12 is not open.`.
- `l, Escape and Cmd+[ on a PR page return to the PRs page with the PR selected`: for each key, the hash becomes `prsHashOf(sdkMain)` and `selectedItem` is `12`.
- The shortcuts-table test (~1228) also iterates `PR_PAGE_KEYS`.

Step 2: run `node --test core/dashboard/dashboard.test.cjs` in `app/`. The new tests fail.

Step 3, implement the PR page:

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
- `GLOSSARY.md`: add, after **PRs page**: `**PR page**: The page of one open PR that no worktree holds. It shows the PR's card and its GitHub item, and checks the PR out.`

Step 4: run `just test` then `just check` in `app/`. All pass.

Constraints: change only `app/core/dashboard/dashboard.html`, `app/core/dashboard/dashboard.test.cjs` and `GLOSSARY.md`. Comments follow `~/.claude/CLAUDE.md`: one sentence that states what the thing is or does.

### T2: Open the PR page from the PRs page
- source: plan task 2
- status: done
- commit: .@eba684a

Implement `### Task 2: Open the PR page from the PRs page` of `plan.md`, with its Global Constraints and Review Focus.

**Files:**
- Modify: `app/core/dashboard/dashboard.html` — `PR_KEYS` (~1404), `SHORTCUTS` PRs page rows (~1536-1537), `runPrAction` (~5418), `isRoot` / `standaloneWorktrees` / `inScope` / `standaloneTitle` (~5670-5732)
- Test: `app/core/dashboard/dashboard.test.cjs`

**Interfaces:**
- Consumes: `prHash`, `parseRoute` kind `pr`, `prPagePr` from T1.
- Produces: the `runPrAction` actions `page` and `window` that open the PR page when no worktree holds the PR.

Step 1, the failing tests:

- `Enter on a new PR opens its PR page and posts nothing`: `checkoutApp()`, `ArrowDown`, `Enter`. The hash equals `prHash(sdkMain, 12)`. `posts` is `[]`.
- `Enter in the filter field opens the PR page of the selected PR`: update the test at ~4841. After `Enter` in the field, the hash equals `prHash(sdkMain, 12)`.
- `Cmd+click on a new PR opens its PR page in a new app window`: replace the test at ~5260. `opened` equals `[prHash(sdkMain, 12)]`, `posts` is `[]` and the hash stays on the PRs page.
- `c on a checked-out PR goes to its worktree page` (~5092) still passes for `c` and `Enter`.
- `Cmd+click on a checked-out PR opens its worktree page in a new app window` (~5246) still passes.
- `c on a new PR checks it out, reloads the repos, then goes to the worktree page` (~5107) still passes.
- `a standalone PRs window may open a PR page of its checkout`: a standalone window on `prsHashOf(sdkMain)`. `Enter` on PR 12 moves the hash to `prHash(sdkMain, 12)`.
- `a standalone PR window names its repo and PR`: `titledApp(prHash(sdkMain, 12), ...)` records `['Jam · sdk #12 <pr 12 title>']`.
- `a standalone PR window keeps other pages out of scope`: navigating to `prsHashOf(sdkMain)` restores the PR page hash.

Step 2: run `node --test core/dashboard/dashboard.test.cjs` in `app/`. The new and changed tests fail.

Step 3, implement:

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

Step 4: run `just test` then `just check` in `app/`. All pass.

Constraints: change only `app/core/dashboard/dashboard.html`, `app/core/dashboard/dashboard.test.cjs` and `GLOSSARY.md`. `PR_KEYS.c` stays the check out. Comments follow `~/.claude/CLAUDE.md`: one sentence that states what the thing is or does.

### T3: Check out from the PR page into a shell tab
- source: plan task 3
- status: done
- commit: .@37cda4b

Implement `### Task 3: Check out from the PR page into a shell tab` of `plan.md`, with its Global Constraints and Review Focus.

**Files:**
- Modify: `app/core/dashboard/dashboard.html` — `PR_PAGE_ACTIONS`, `PR_PAGE_KEYS`, `prPageHolder`, `SHORTCUTS` PR page section, `standaloneWorktrees` (~5677), `recordPageOrigin` (~5655)
- Test: `app/core/dashboard/dashboard.test.cjs`

**Interfaces:**
- Consumes: `prPageKey`, `onPrPageCardAction`, `prPageHolder`, `PR_PAGE_ACTIONS`, `PR_PAGE_KEYS` from T1; `prCheckout(path, pr)` and `openWorktree(path, program)` as they exist.
- Produces: `checkOutPrPage(path: string, pr: object): Promise<void>`, and the set `prPageCheckouts` of `prBusyKey` values whose check out the PR page runs.

Step 1, the failing tests. Use `prPageApp` from T1 with `terminalStubs(app)`, and `finishCheckout`.

- `c on a PR page checks it out and opens a shell tab on the worktree page`: `c` → `posts` equals `[checkoutUrl(12)]` and the card shows `checking out…`. After `finishCheckout`, the hash equals `worktreeHashOf(fixLogin.path)`, one socket opens with `program=shell`, and `tabNames(app)` equals `['shell 1*']`.
- `the check-out button on a PR page does the same`: click the card button with `data-action="checkout"`. Same assertions.
- `the repos reload of the page's own check out does not show the GitHub item`: during `finishCheckout`, no recorded hash equals `githubHashOf(fixLogin.path)`.
- `a second key during a PR page check out sends nothing`: `c`, `c`, button click. `posts` equals `[checkoutUrl(12)]`.
- `a failed PR page check out keeps the page and tells the error`: answer the check out with a 409. The hash stays on the PR page. The modal text is `Could not check out PR #12: <body>`. `prBusy.size` is `0`.
- `leaving the PR page during its check out opens no tab`: `c`, then navigate to `prsHashOf(sdkMain)`, then `finishCheckout`. No socket opens. The hash stays on the PRs page.
- `c on a PR page whose PR is not open does nothing`: on `prHash(sdkMain, 99)`, `press(app, 'c')` returns false and `posts` is `[]`.
- `a standalone PR window keeps the new worktree in scope after check out`: a standalone window on `prHash(sdkMain, 12)`. After `c` and `finishCheckout`, the hash equals `worktreeHashOf(fixLogin.path)`. A back key there returns to `prHash(sdkMain, 12)`, which then shows `githubHashOf(fixLogin.path)`.
- `a back key on a worktree page entered from a PR page returns to the PRs page`: main window, `c` on the PR page, `finishCheckout`, then `l`. The hash equals `prsHashOf(sdkMain)` and `selectedItem` is `12`.

Step 2: run `node --test core/dashboard/dashboard.test.cjs` in `app/`. The new tests fail.

Step 3, implement:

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

Step 4: run `just test` then `just check` in `app/`. All pass.

Constraints: change only `app/core/dashboard/dashboard.html`, `app/core/dashboard/dashboard.test.cjs` and `GLOSSARY.md`. Comments follow `~/.claude/CLAUDE.md`: one sentence that states what the thing is or does.

### T4: In a browser, a PR page whose PR gains a worktree goes to an empty page
- source: round 1 F1
- status: done
- commit: .@df1aea0

Problem: `render()` always replaces a PR page whose PR has a worktree with `githubHash(holder)`. In a browser, `hasGithubItem` is false, so that route has no GitHub item. The user sees a worktree card, a bar with only `Terminal`, no current item and an empty pane. The sibling `opensOnGithub` checks `hasGithubItem` before it goes to the GitHub item. A common trigger: in a browser, press `c` on the PR page, then the browser's Back button.

Location: `app/core/dashboard/dashboard.html:5812 (5812-5816)`. The browser test at `app/core/dashboard/dashboard.test.cjs:5597` asserts the empty page.

Suggested fix: go to `hasGithubItem(holder) ? githubHash(holder) : worktreeHash(holder)`. Make the browser test at `dashboard.test.cjs:5597` expect the worktree hash. Add an app variant that expects the GitHub item.

### T5: A back key from the PR page drops the PRs page filter
- source: round 1 F2
- status: done
- commit: .@4515b06

Problem: Enter on a filtered PRs page now opens the PR page, and a back key then lands on an unfiltered list. `render()` clears `prFilter` on every route but `prs`. `prPageKey` restores only `selectedItem`, and the `pr` branch of `recordPageOrigin` records no filter. Before this change, Enter opened the worktree page, and `leavePage` restored the filter. The test "back from a page entered from a PRs page restores its selection and filter" (`app/core/dashboard/dashboard.test.cjs:5402`) sets that convention. PR page, then `c`, then a back key on the worktree page also loses the filter.

Location: `app/core/dashboard/dashboard.html:6160 (6160-6168)`, and the `pr` branch of `recordPageOrigin` at `dashboard.html:5866`.

Suggested fix: keep the PRs page filter with the PR page as its origin when Enter leaves the PRs page. Restore it in `prPageKey`, and carry it in the `pr` branch of `recordPageOrigin`. Extend the test at `dashboard.test.cjs:5644` to type a filter first, and cover PR page, `c`, then back.

### T6: ⌘= and ⌘- on the PR page change the board font, not the GitHub view
- source: round 1 F3
- status: done
- commit: .@fc8e618

Problem: `stepTextSize` zooms the GitHub view only on `home` and `github` routes. The new `pr` route falls through to `stepFontSize`. In the app, the PR page shows the PR in the GitHub view, so the "Everywhere" row "Make the text of the shown tab bigger or smaller" acts on the wrong thing there.

Location: `app/core/dashboard/dashboard.html:6605`.

Suggested fix: add `kind === 'pr'` to the `stepGithubZoom` branch of `stepTextSize`. `showGithubView` already sends `githubZoom` for the PR page target. Add a test.

### T7: The standalone PR window scope test does not test scope
- source: round 1 F4
- status: done
- commit: .@5ea7a37

Problem: "a standalone PR window keeps the new worktree in scope after check out" passes even when the new worktree is out of scope. `openWorktree` renders, which sets `shownHash` to the worktree hash before the test sends `hashchange`. The out-of-scope restore in `onHashChange` then writes the same hash. Mutation: make the `pr` branch of `standaloneWorktrees` (`app/core/dashboard/dashboard.html:5895`) `return []`. All 442 tests still pass.

Location: `app/core/dashboard/dashboard.test.cjs:5777`.

Suggested fix: after the check out, assert `scoped(app, githubHashOf(fixLogin.path))` and `scoped(app, worktreeHashOf(fixLogin.path))`. Or `navigate` to the GitHub item of the new worktree and assert that the hash stays there. Check that the test fails under the mutation.
