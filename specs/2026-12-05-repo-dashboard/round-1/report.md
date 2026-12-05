# Verify: b3113d9..95fc04d

- target: b3113d9..95fc04d
- repo: /Users/renato/Sources/octonato/jam-factory/repo-dashboard
- branch: octonato/repo-dashboard
- head: 95fc04d
- pr: none
- run: factory:octonato/jam-factory/repo-dashboard/session-20261205-0812-07f7df6/round-1/

## Reviewers

- jam:independent-reviewer: 2533 changed lines
- superpowers:requesting-code-review: 2533 changed lines

## Findings

### F1: The removed Sessions page leaves dead card actions
- severity: **should-fix**
- location: app/core/dashboard/dashboard.html:1288
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

The diff removes the session rows and the Sessions-list keys. Those were the only code that rendered `CARD_ACTIONS` and passed actions other than archive to `runAction`. Now `onCardAction` (dashboard.html:2132) is the only caller of `runAction`, and `#session-card` renders only `STRIP_ACTIONS`, the archive button (dashboard.html:4138). So five `CARD_ACTIONS` entries (dashboard.html:1288 (1288-1295)), the `worktree`, `lazygit` and `openTool` branches of `runAction` (dashboard.html:5338) and `goToWorktree` (dashboard.html:5346) never run. `.row .body` (dashboard.html:214) also keeps a 3-column grid and anchor styles. Both remaining row kinds override that grid.

**Evidence:** At base b3113d9, dashboard.html rendered `actionButtons(CARD_ACTIONS)` at line 2197 and called `runAction(session, ACTION_KEYS[key])` at line 5529. Neither call exists at head. Mutation: in a scratch copy, I cut `CARD_ACTIONS` to the archive entry, made `runAction` archive-only and deleted `goToWorktree`. `node --test` on the dashboard tests still passes 451 of 451. Both reviewers report the same result.

**Suggested fix:** Define `STRIP_ACTIONS` with the archive entry alone. Call `archiveSession` from `onCardAction`. Delete `CARD_ACTIONS`, `runAction` and `goToWorktree`. Trim `.row .body` to the rules the PR and wip rows use. Update app/core/dashboard/dashboard.test.cjs:1117, which reads `CARD_ACTIONS`.

### F2: A failed refresh after a server restart wipes the tile's values
- severity: **should-fix**
- location: app/core/dashboard/dashboard.html:1940
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

`refreshRepoGithub` replaces the tile's data with the server reply. The server keeps the last values only in its in-memory cache (app/core/src/server/repo_github.rs:163). After `jam-factory-server` restarts, a failed `gh` call returns a null name, version and PR count, and the tile drops the values it showed. The function's own comment (dashboard.html:1925) says a failed fetch keeps the shown values, and the sibling `loadPrs` keeps its shown list on an error reply (dashboard.html:1827).

**Evidence:** Probe test in a scratch copy. The tile shows `akka-javasdk akka/sdk v3.4.1 3 PRs 2 worktrees 0 sessions 0 terminals`. A refresh returns `{name: null, version: null, prs: null, error: 'gh: offline'}`. The tile then reads `sdk akka/sdk – PRs 2 worktrees 0 sessions 0 terminals gh: offline`. The test `a tile shows the GitHub error, and a failed refresh keeps its values` (dashboard.test.cjs:4509) covers only an error reply that carries values and a transport failure.

**Suggested fix:** When the reply has an error, keep each shown value whose reply field is null (`name: reply.name ?? shown.name`, and the same for `version` and `prs`). Add a test for the null reply.

### F3: An error tile still opens the PRs page
- severity: **should-fix**
- location: app/core/dashboard/dashboard.html:2608
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

`onDashboardClick` never checks `repo.error`. A click on an error tile opens the PRs page of the broken checkout, and ⌘-click in the app opens that page in a window. That page runs `gh pr list` in the broken folder. Its `+` button does nothing, because `createWorktree` returns early for a repo with an error (dashboard.html:5398). README.md:217 says such a repo "shows only the error", and the sibling `jumpRows` gives a checkout with an error no rows (dashboard.html:4386). The `.repo-tile` rules (dashboard.html:157, dashboard.html:168) also give error tiles the pointer cursor and the hover border.

**Evidence:** Probe test in a scratch copy: after `tilesApp()` and `clickTile(app, brokenPath)`, `location.hash` is `#/prs/%2Fs%2Fx%2Fbroken` instead of `#/`. The test `an error tile has no buttons` (dashboard.test.cjs:4586) checks only that the tile has no buttons.

**Suggested fix:** In `onDashboardClick`, return when `findRepo(path)?.error !== null`. Give error tiles a class with no pointer cursor and no hover border. Add a test that clicks the broken tile.

### F5: The README leaves out the automatic refresh
- severity: **nit**
- location: README.md:217
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

The new home page paragraph names only the refresh button. It does not say that the tiles refresh every 5 minutes, one repo at a time, while the home page shows. A reader cannot tell that the GitHub data updates on its own.

**Suggested fix:** Add one sentence: while the home page shows, Jam Board refreshes the GitHub data of each repo every 5 minutes, one repo at a time.

## Dropped

- F4: The GLOSSARY.md entry for Home page lacks the "dashboard" alias: fails rule 4: README.md and GLOSSARY.md:30 call the page "home page" throughout, and README.md:146 already uses "the dashboard" for the whole page at `dashboard.html`. The route kind `dashboard` and `renderDashboard` are local names, which `AGENTS.md` says to skip. No reader meets a wrong term.
- F6: One stuck refresh stops all scheduled refreshes (dashboard.html:1948): fails rule 3: no fetch in dashboard.html sets a timeout (`fetchText`, dashboard.html:1592), and `SystemRunner` runs `gh` with none (app/core/src/server/prs.rs:110). The PRs page refresh hangs the same way. See Q2.
- F7: Clock skew can cause endless refreshes (dashboard.html:1954): fails rule 4: the server binds `127.0.0.1` (app/core/src/server/mod.rs:74) and answers only a local `Host` header (mod.rs:147). The page and the server run on one machine and share one clock. See Q3.
- F8: ⌘-click opens no new browser tab (dashboard.html:2568): fails rule 3: the wip and PR rows of the PRs page are `div`s too (dashboard.html:2857, dashboard.html:2968), with the same ⌘-click handling. The test at dashboard.test.cjs:4557 pins in-place opening in a browser.
- F9: No keyboard path to a tile (dashboard.html:6408): fails rule 4: the key handler returns early on the dashboard on purpose. Missing arrow-key selection is a design choice, not a failure.

## Open questions

- Q1: Each page runs its own scheduler. The app window and a browser tab on `#/` each refresh every repo every 5 minutes, at nearly the same time, so two refreshes can overlap. Does "at most one refresh at a time" mean per page or per server?
- Q2 (F6): Nothing times out a refresh. A hung `gh` call keeps `refreshing: true`, and `nextDueRepo` (dashboard.html:1947) then returns null for every repo until the page reloads. Should a refresh time out?
- Q3 (F7): `nextDueRepo` compares the server's `fetchedAt` with the page's `Date.now()`. If the page clock ran 5 minutes or more ahead, every tick would fetch the first repo again. Should the page age a fresh reply by its own receive time?
- Q4: `View` in app/src-tauri/src/github_view.rs:47 keeps one variant, `Worktree`, and `VIEWS` is `[View; 1]` (github_view.rs:42). Does the enum stay only to keep the JS `view` parameter stable?
