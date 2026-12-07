# Clearer PRs page rows Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the PRs page rows easier to read: a green path line, hidden agent worktrees, a board-only `reviewed` chip with an orange bell, and a row click that opens the worktree.

**Architecture:** Every change is in the single-file dashboard `app/core/dashboard/dashboard.html` (CSS, constants and render functions), its Node test file `app/core/dashboard/dashboard.test.cjs`, and `GLOSSARY.md`. No server change.

**Tech Stack:** Plain HTML, CSS and JavaScript; `node --test` for the dashboard tests.

**Spec:** `factory:octonato/jam-factory/pr-page-layout/session-20261207-1914-b5e29e1/spec.md`

## Global Constraints

- Run the dashboard tests from `app/`: `node --test core/dashboard/dashboard.test.cjs`. The whole file must pass at the end of each task.
- Code comments follow `~/.claude/CLAUDE.md`: one sentence that states what the thing is or does.
- Colors: green is `var(--good)`, orange is `var(--warning)`.
- Icons are 16×16 SVG line icons drawn with `stroke: currentColor`, as `MARK_ICONS` holds them. No emoji.
- Hover texts stay as they are today.
- Existing tests whose expected markup or text changes because of this spec get updated to the new behavior, not deleted. Rename a test when its name no longer says what it checks.

## Review Focus

- A notification on a PR without a submitted board review (a live review session watches it). The PR row must still show the activity: it shows a standalone orange bell mark. Task 4 pins it.
- A PR row with a worktree while `checking out…` or `refreshing…` runs. The state shows on the path line, not next to the branches. Task 2 pins it.
- A worktree row whose line counts are not fetched yet. The title line keeps its layout with an empty right cell. Task 2 pins it.
- A temp worktree whose branch matches an open PR. The PR row shows no path line, since the worktree is hidden. Task 1 pins it.
- A click on a checked-out PR row while its checkout state is busy. The click opens nothing new and posts nothing. Task 3 pins it.

---

### Task 1: Hide agent worktrees in temp folders

**Files:**
- Modify: `app/core/dashboard/dashboard.html` (`loadRepos`, near line 1877; a new constant near `NO_REPOS`)
- Test: `app/core/dashboard/dashboard.test.cjs`

**Interfaces:**
- Produces: `TEMP_FOLDERS` (array of path prefixes) and `isTempWorktree(path: string) -> boolean`.

- [ ] **Step 1: Write the failing tests**

Test `the repos list drops worktrees in temp folders`: answer `api/repos` with one repo whose worktrees are `/s/akka/sdk/fix-login`, `/tmp/claude-502/a`, `/private/tmp/claude-502/b`, `/var/folders/xy/T/c` and `/private/var/folders/xy/T/d`. Assert:
- `reposState.repos[0].worktrees.map((w) => w.path)` deep-equals `['/s/akka/sdk/fix-login']`.
- The repo tile counts read `1 worktree`.
- The jump pop-up `worktree` rows list only `/s/akka/sdk/fix-login`.

Test `a temp worktree on a PR branch leaves the PR row without a path line`: add a worktree `{ path: '/private/tmp/claude-502/x', branch: 'alice/fix-login', head: null }` to `prPageRepos`. Assert that `prWorktree(reposState.repos[0], prsState.prs[0])` is `undefined` and the PR 12 row text equals `prTexts[0]`.

- [ ] **Step 2: Run them to verify they fail**

Run: `node --test --test-name-pattern "temp" core/dashboard/dashboard.test.cjs`
Expected: FAIL, the temp worktrees are still listed.

- [ ] **Step 3: Implement**

- Add `TEMP_FOLDERS = ['/tmp/', '/private/tmp/', '/var/folders/', '/private/var/folders/']`.
- Add `isTempWorktree(path)`: true when `path` starts with one of `TEMP_FOLDERS`.
- In `loadRepos`, store each repo with `worktrees` filtered by `!isTempWorktree(worktree.path)`. Keep repos whose `worktrees` is not an array as they are.

- [ ] **Step 4: Run the whole test file**

Run: `node --test core/dashboard/dashboard.test.cjs`
Expected: PASS.

- [ ] **Step 5: Commit**

---

### Task 2: Green path line between the title and the branches

**Files:**
- Modify: `app/core/dashboard/dashboard.html`: CSS near lines 240-243 and 339; `wipRowHtml` (line 3027); `prMarker` (line 3073); `prBodyHtml` (line 3088)
- Test: `app/core/dashboard/dashboard.test.cjs`

**Interfaces:**
- Produces: `prMarker(repo, pr, worktree) -> string` returns the path line span or `''`. `prBodyHtml(pr, marker)` keeps its signature. Task 4 reuses both unchanged.

The body is a two-column grid. The left column is `minmax(0, 1fr)` and the right column is `auto`. Replace the rule `.row.pr .body > :nth-child(even), .row.wip .body > :nth-child(even) { justify-self: end; }` with a class rule `.row .body > .end { justify-self: end; }`. Mark each right-column span with `end`. The path line spans both columns: `.row .body > .path { grid-column: 1 / -1; }`.

Body children, in order:

| Row | Children |
|---|---|
| PR with a path line | `name`, `label end` (author · lines), `label path` (marker), `label` (branches), `label end` (CI · review) |
| PR without a path line | `name`, `label end` (author · lines), `label` (branches), `label end` (CI · review) |
| Worktree without a PR | `name`, `label end` (lines, or empty), `label path` (marker), `label` (branch or head) |

- [ ] **Step 1: Update the tests to the new layout**

- `a checked-out PR shows the marker and its worktree`: the PR 12 row text becomes `'#12 Fix login alice · +10 −3 akka/sdk/fix-login main ← alice/fix-login CI passing · approved'`. Also assert the HTML holds `<span class="label path"><span class="marker">akka/sdk/fix-login</span></span>` and no `●` before the path.
- New test `a PR row shows the checkout and refresh states on the path line`: add the busy key of PR 7 to `prBusy`, then render. Assert the row holds `<span class="label path"><span class="marker">checking out…</span></span>` before `main ← docs`. Repeat with `prRefreshing` and `refreshing…` for PR 12 with `fixLogin` checked out.
- Worktree row tests (`wipRows`): a worktree row with stats `{ additions: 3, deletions: 1, title: 'Add the bell icon' }` on branch `bell` reads `Add the bell icon +3 −1 akka/sdk/bell bell`. Without stats it reads `--- akka/sdk/bell bell`, and the body still holds an empty `<span class="label end"></span>` second.
- New test `the path marker is green`: assert the stylesheet holds `.row .marker { color: var(--good); }`.

- [ ] **Step 2: Run them to verify they fail**

Run: `node --test --test-name-pattern "marker|path line|worktree row" core/dashboard/dashboard.test.cjs`
Expected: FAIL.

- [ ] **Step 3: Implement**

- `prMarker` returns `<span class="label path"><span class="marker">…</span></span>`, with the short path, `checking out…` or `refreshing…`. It drops the `● ` prefix.
- `prBodyHtml` puts the marker line between the name/author line and the branches/CI line. The branches span no longer joins the marker with ` · `.
- `wipRowHtml` emits the children in the table order. The lines span holds `+N −M` without a leading ` · `.
- CSS: `.row .marker { color: var(--good); }`, the `end` and `path` rules above.
- Update the comments of `prMarker`, `prBodyHtml` and `wipRowHtml` to the new content.

- [ ] **Step 4: Run the whole test file**

Run: `node --test core/dashboard/dashboard.test.cjs`
Expected: PASS. Update other row-text expectations that only changed by layout.

- [ ] **Step 5: Commit**

---

### Task 3: A row click opens the worktree; drop the worktree icon

**Files:**
- Modify: `app/core/dashboard/dashboard.html`: `PR_ACTIONS` and `WIP_ACTIONS` (lines 1355-1373); `PR_CHECKOUT_TITLE` (line 1403); `prActions` (line 3048); `prRowHtml` (line 3152); `onPrListClick` (line 3263)
- Test: `app/core/dashboard/dashboard.test.cjs`

**Interfaces:**
- Consumes: `runPrAction(path, pr, 'page')`, which opens the worktree page of a held PR and the PR page of a PR no worktree holds. `runWipAction(main, path, 'worktree')`.
- Produces: none.

- [ ] **Step 1: Update the tests**

- Rename `a click on a checked-out PR row only selects it` to `a click on a checked-out PR row opens its worktree page`. Assert `posts` is `[]`, `selectedItem` is `12`, and `location.hash` is `worktreeHash(fixLogin.path)`, as the test file builds that hash.
- New test `a click on a worktree row without a PR opens its worktree page`: click a worktree row, as `Cmd+click on a worktree without a PR opens its worktree page in a new app window` does without `metaKey`. Assert `selectedItem` is its path and `location.hash` is its worktree hash.
- New test `a click on a checked-out PR row whose refresh runs posts nothing`: add the busy key of PR 12 to `prRefreshing`, click it, and assert `posts` is `[]`.
- `the row icons show their keys` and `the row icons run the same actions`: PR rows and worktree rows hold no `data-action="worktree"`. The first icon of each row is `zed`.
- Keep the tests of `a click on a PR row selects it and opens its PR page` and the Cmd+click tests unchanged. They must still pass.
- Keep the `c` and `Enter` key tests unchanged. They must still pass.

- [ ] **Step 2: Run them to verify they fail**

Run: `node --test --test-name-pattern "click|row icons" core/dashboard/dashboard.test.cjs`
Expected: FAIL.

- [ ] **Step 3: Implement**

- Remove the `worktree` entry from `PR_ACTIONS` and `WIP_ACTIONS`.
- Remove `PR_CHECKOUT_TITLE` and `prActions`. `prRowHtml` passes `PR_ACTIONS` to `actionButtons`.
- In `onPrListClick`, after the Cmd+click branch: a worktree row runs `runWipAction(prsView.path, selectedItem, 'worktree')`. A PR row runs `runPrAction(prsView.path, pr, 'page')` whether or not a worktree holds it.
- Keep `PR_KEYS` and `WIP_KEYS` as they are.
- Update the comment of `onPrListClick`.

- [ ] **Step 4: Run the whole test file**

Run: `node --test core/dashboard/dashboard.test.cjs`
Expected: PASS.

- [ ] **Step 5: Commit**

---

### Task 4: Board-only `reviewed` chip and the orange bell

**Files:**
- Modify: `app/core/dashboard/dashboard.html`: CSS near lines 266-288 and 333-334; `ACTION_ICONS.dismiss` (line 1323); `MARK_ICONS` (line 1326); `NOTIFY_DOT` and `REVIEWED_TITLE` (lines 1351-1354); `worktreePrHtml` and `dismissAction` (lines 2402-2429); `repoTileHtml` (line 2703); `prChips` (line 3064); `prRowHtml` (line 3139); `prPageCardHtml` (line 3331)
- Modify: `GLOSSARY.md` (the `Notification dot` entry, line 72)
- Test: `app/core/dashboard/dashboard.test.cjs`

**Interfaces:**
- Consumes: `hasSubmittedReview(repo, worktree, pr)`, `worktreeNotification(path)`, `markHtml(tone, title, icon)`.
- Produces:
  - `MARK_ICONS.bell`: `'<path d="M4 7a4 4 0 0 1 8 0v3.5l1.5 2h-11l1.5-2z"/><path d="M6.5 14.25a1.5 1.5 0 0 0 3 0"/>'`
  - `BELL_TITLE = 'New commits or comments since your review'`
  - `prChips(repo, pr, worktree) -> string`. `worktree` may be `undefined`.

`prChips` returns, in order:

1. With `worktree` and `hasSubmittedReview(repo, worktree, pr)`:
   - with a notification: `<span class="pr-chip reviewed notified" title="${BELL_TITLE}">reviewed<svg viewBox="0 0 16 16" aria-hidden="true">${MARK_ICONS.bell}</svg></span>`
   - without one: `<span class="pr-chip reviewed" title="${REVIEWED_TITLE}">reviewed</span>`
2. Else, with `worktree` and a notification: `markHtml('notify', BELL_TITLE, MARK_ICONS.bell)`.
3. Else, with `pr.reviewRequested`: `<span class="pr-chip to-review">to review</span>`.
4. Then, with `pr.draft`: `<span class="pr-chip draft">draft</span>`.

GitHub reviews (`pr.reviewers`) no longer add a chip. `prGroup` keeps using `pr.reviewers`.

- [ ] **Step 1: Update the tests**

- `a PR row shows its chips, …`: PR 12 and PR 3 have GitHub reviewers but no board review, so they show no `reviewed` chip. The chips become `[[2, ''], [12, ''], [7, 'to review draft'], [3, 'draft']]`. Add a PR with `reviewRequested: true` and GitHub reviewers: it shows `to review`.
- `submitted reviews show green on the card and PR row without a live session`: the PR 12 row and the worktree card hold `<span class="pr-chip reviewed" title="Review submitted. No new commits or comments.">reviewed</span>`. Neither holds `notify-dot` or `icon reviewed`. PR 7 holds no `reviewed` chip.
- New test `new activity on a reviewed PR turns its chip orange with a bell`: notifications `[fixLoginNotification]` and reviewed `[fixLoginReview]`. The PR 12 row holds `class="pr-chip reviewed notified" title="New commits or comments since your review">reviewed<svg` and the bell path `M4 7a4 4 0 0 1 8 0`. After the dismiss (`x` on the worktree page) and the next notifications reply without the notification, the row holds the green chip again.
- New test `a notification without a submitted review shows a bell mark on the PR row`: notifications `[fixLoginNotification]`, reviewed `[]`. The row holds `<span class="pr-mark notify" title="New commits or comments since your review">` and no `pr-chip reviewed`.
- `the PR row shows the dot`: rename to `the PR row shows the bell`, and assert on the chip or mark above.
- Repo tile: the tile title of a repo with one notification holds `<span class="pr-mark notify" title="New commits or comments on 1 PR you review">` and no `notify-dot`.
- Worktree card: `a notification shows the dot on the worktree card` becomes `a notification shows the bell on the worktree card`. The dismiss button keeps its title and holds the bell path. After the dismiss, the card holds the green chip and no `icon reviewed`.
- `archiving a session leaves its reviewed API status green` and `an invalid poll cannot remove a green dot`: assert on the green chip instead of `icon reviewed` or `notify-dot reviewed`.
- `a live review and GitHub reviewers do not imply a submitted review`: the card holds no `pr-chip reviewed`.
- New test `the bell is orange`: the stylesheet holds `.pr-chip.notified { --chip: var(--warning); }`, `.pr-mark.notify { color: var(--warning); }` and `.icon[data-action="dismiss"], .icon[data-action="dismiss"]:hover { color: var(--warning); }`.

- [ ] **Step 2: Run them to verify they fail**

Run: `node --test --test-name-pattern "chip|bell|dot|reviewed|notification" core/dashboard/dashboard.test.cjs`
Expected: FAIL.

- [ ] **Step 3: Implement**

- Add `MARK_ICONS.bell` and `BELL_TITLE`. Remove `NOTIFY_DOT` and `ACTION_ICONS.dismiss`.
- `prChips(repo, pr, worktree)` as above. `prRowHtml` calls `prChips(repo, pr, worktree)` and drops `dot`, `notified` and `reviewed`. `prPageCardHtml` calls `prChips(repo, pr, undefined)`.
- `worktreePrHtml` shows `prChips(repo, pr, worktree)`, without the draft chip duplicated. It drops the `icon reviewed` span. Its dismiss button shows only while there is a notification.
- `dismissAction` uses `MARK_ICONS.bell` as its icon.
- `repoTileHtml` shows `markHtml('notify', …same title…, MARK_ICONS.bell)` in place of the dot.
- CSS: remove `.notify-dot` rules and `.icon.reviewed`. Add `.pr-chip.notified { --chip: var(--warning); }`, `.pr-chip.notified { display: inline-flex; align-items: center; gap: 4px; }`, a `.pr-chip svg` size and stroke matching `.pr-mark svg`, `.pr-mark.notify { color: var(--warning); }`, `.repo-tile .pr-mark.notify { display: inline-flex; margin-left: 6px; vertical-align: middle; }`, and the dismiss color `var(--warning)`.
- Update the comments of every changed function and constant.
- `GLOSSARY.md`: replace the `Notification dot` entry with:

  `**Reviewed chip**: The chip on a PR row and a worktree card when a Jam Board review of the PR posted its comment from the PR's worktree, including an archived review. It turns orange with a bell when new commits or comments need attention. Dismissing the bell acknowledges the activity.`

  Add after it:

  `**Notification bell**: The orange bell that marks new commits or comments on a PR you review. It shows in the reviewed chip, on a PR row without one, on the dismiss button of the worktree card, and on a repo tile for any of its PRs.`

- [ ] **Step 4: Run the whole test file**

Run: `node --test core/dashboard/dashboard.test.cjs`
Expected: PASS.

- [ ] **Step 5: Commit**
