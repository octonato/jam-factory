# Tasks: session-20261207-1914-b5e29e1

### T1: Hide agent worktrees in temp folders
- source: plan task 1
- status: done
- commit: .@9729f62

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

Global constraints (from the plan):
- Run the dashboard tests from `app/`: `node --test core/dashboard/dashboard.test.cjs`. The whole file must pass at the end of each task.
- Code comments follow `~/.claude/CLAUDE.md`: one sentence that states what the thing is or does.
- Existing tests whose expected markup or text changes because of this spec get updated to the new behavior, not deleted. Rename a test when its name no longer says what it checks.

### T2: Green path line between the title and the branches
- source: plan task 2
- status: done
- commit: .@75881f9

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

Global constraints (from the plan):
- Run the dashboard tests from `app/`: `node --test core/dashboard/dashboard.test.cjs`. The whole file must pass at the end of each task.
- Code comments follow `~/.claude/CLAUDE.md`: one sentence that states what the thing is or does.
- Colors: green is `var(--good)`, orange is `var(--warning)`.
- Existing tests whose expected markup or text changes because of this spec get updated to the new behavior, not deleted. Rename a test when its name no longer says what it checks.

### T3: A row click opens the worktree; drop the worktree icon
- source: plan task 3
- status: done
- commit: .@d42a4c1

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

Global constraints (from the plan):
- Run the dashboard tests from `app/`: `node --test core/dashboard/dashboard.test.cjs`. The whole file must pass at the end of each task.
- Code comments follow `~/.claude/CLAUDE.md`: one sentence that states what the thing is or does.
- Existing tests whose expected markup or text changes because of this spec get updated to the new behavior, not deleted. Rename a test when its name no longer says what it checks.

### T4: Board-only `reviewed` chip and the orange bell
- source: plan task 4
- status: done
- commit: .@51af4f6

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

Global constraints (from the plan):
- Run the dashboard tests from `app/`: `node --test core/dashboard/dashboard.test.cjs`. The whole file must pass at the end of each task.
- Code comments follow `~/.claude/CLAUDE.md`: one sentence that states what the thing is or does.
- Colors: green is `var(--good)`, orange is `var(--warning)`.
- Icons are 16×16 SVG line icons drawn with `stroke: currentColor`, as `MARK_ICONS` holds them. No emoji.
- Hover texts stay as they are today.
- Existing tests whose expected markup or text changes because of this spec get updated to the new behavior, not deleted. Rename a test when its name no longer says what it checks.
- Review focus: a notification on a PR without a submitted board review must still show on its PR row, as a standalone orange bell mark.

### T5: `c` on a PR that a temp worktree holds opens a dead worktree page
- source: round 1 F1
- status: done
- commit: .@e97c966

**Problem:** `loadRepos` now drops temp worktrees from `reposState`, but the server still lists them. So `prWorktree` treats the PR as not checked out, and `c` posts `api/prs/checkout`. The server finds the temp worktree on the branch and returns its path (`app/core/src/server/prs.rs:596` (596-603)). `runPrAction` then opens `#/worktree/<temp path>`, and `findWorktree` returns null there, so the page shows only "not a configured worktree". The `r`, `e` and `i` keys and the PR page's Check out button also go through `prCheckout`, so they open the hidden worktree.

**Location:** `app/core/dashboard/dashboard.html:1881` (`loadRepos`), with `prCheckout` (near line 5828) and `runPrAction` (near line 5933).

**Evidence:** probe with `prPageRepos` plus `{ path: '/private/tmp/claude-502/agent', branch: 'alice/fix-login' }`: press ArrowDown, press `c`, answer the checkout with the temp path. Result: hash `#/worktree/%2Fprivate%2Ftmp%2Fclaude-502%2Fagent`, page `not a configured worktree`.

**Fix (chosen in triage):** keep the client-only filter. In `prCheckout`, when the checkout returns a folder for which `isTempWorktree(folder)` is true, call `tell` with a message such as `PR #12 is checked out in an agent worktree at /private/tmp/claude-502/agent.` and return `null`. Every caller of `prCheckout` already stops on `null`, so no action opens the hidden worktree. Do not change the server.

**Tests:** extend `a temp worktree on a PR branch leaves the PR row without a path line` (`app/core/dashboard/dashboard.test.cjs`, near line 4610), or add a test next to it: press ArrowDown and `c`, answer the checkout with the temp path. Assert the hash stays on the PRs page, `app.context.messages` holds the message, and no `open` post follows. Add the same check for the `e` key (Zed): no `api/worktrees/open` post for the temp path.

Global constraints (from the plan):
- Run the dashboard tests from `app/`: `node --test core/dashboard/dashboard.test.cjs`. The whole file must pass.
- Code comments follow `~/.claude/CLAUDE.md`: one sentence that states what the thing is or does.

### T6: No test pins the right-aligned cells of a PR row
- source: round 1 F2
- status: done
- commit: .@d9bda20

**Problem:** the PR row right-aligns its author cell and its CI cell through the `end` class (`app/core/dashboard/dashboard.html:3099` and `:3102`), not by position. No test asserts which PR row cells carry `end`. The test near `app/core/dashboard/dashboard.test.cjs:4604` checks only the CSS rule. Only the worktree row markup is asserted (near line 5557).

**Evidence:** changing `<span class="label end">${ci} · ${review}</span>` to `<span class="label">` leaves all tests passing. Removing `end` from both PR row spans also leaves all tests passing.

**Fix:** add a test that asserts the body markup of a PR row without a worktree and a PR row with one, as the worktree row test near line 5557 does. Assert the class sequence of the body children:
- without a worktree: `name`, `label end`, `label`, `label end`
- with a worktree: `name`, `label end`, `label path`, `label`, `label end`

No production code change.

Global constraints (from the plan):
- Run the dashboard tests from `app/`: `node --test core/dashboard/dashboard.test.cjs`. The whole file must pass.
- Code comments follow `~/.claude/CLAUDE.md`: one sentence that states what the thing is or does.
