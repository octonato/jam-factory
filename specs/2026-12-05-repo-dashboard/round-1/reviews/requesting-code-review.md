## Review: repo dashboard (b3113d9..95fc04d)

I reviewed the whole diff myself in two passes: first the Rust and docs, then `dashboard.html` and its tests. I ran the gates on a `git archive` copy of 95fc04d in the scratchpad. The user's checkout was not touched, and `git status` is still clean.

- `just check` passes.
- `node --test core/dashboard/dashboard.test.cjs` passes 451 of 451.
- `cargo test --all-targets --no-fail-fast`, run outside the sandbox, passes in every crate except 6 tests in `server::pty` and `server::terminal`.
  - Those same 6 fail at base b3113d9 in the same full run.
  - At head they pass when run on their own.
  - None of those files is in the diff, so the failures come from the environment.

### Strengths
- **Server side, `app/core/src/server/repo_github.rs`:**
  - One `gh api graphql` query gets the name, the latest release and the newest tag. This uses the API and scrapes no pages.
  - The PR count reuses `prs::list_prs`, so it matches the PRs page and drops bot PRs, as the test with dependabot shows. A refresh from a tile also warms the PR cache.
  - When one part fails, that part falls back to its last cached value.
  - `path` must name a configured main checkout.
  - The tests use a stub runner, so no real `gh` runs.
- **Client scheduler:**
  - It is small and easy to test. `nextDueRepo` picks repos in config order and skips repos with an error.
  - It waits for the cached loads, keeps 3 s between the end of one refresh and the start of the next, and never runs two refreshes of the same repo.
  - The node tests cover each of these rules, plus visibility and the button skipping the gap.
- **Removal is thorough:**
  - Nothing is left of `#/sessions`, `#/terminals`, `View::Home`, `github-home`, `HOME_URL` or the org filter.
  - The Tauri side is simpler now.
  - GLOSSARY.md (Home page, Repo tile, both marks, GitHub view) and README.md describe the new page, as `AGENTS.md` asks.

### Issues

#### Critical (Must Fix)
None.

#### Important (Should Fix)

**1. An error tile still opens the PRs page.**
- **Where:** `app/core/dashboard/dashboard.html:2608` (2608-2620). The CSS at dashboard.html:157 and :168 also gives every tile a pointer cursor and an accent border on hover.
- **What goes wrong:** the spec says a repo whose folder or config fails "offers no actions", and README.md:217 says it "shows only the error". But `onDashboardClick` never checks `repo.error`.
- **Evidence:** I ran a probe test with the `tileRepos` fixture. Clicking the `x/broken` tile set the hash to `#/prs/%2Fs%2Fx%2Fbroken`. Navigating there drew the full PRs page (card, filter, list). `renderPrsPage` then calls `loadPrs`, which runs `gh pr list` in the broken folder. The card's `+` button does nothing, because `createWorktree` returns early for a repo with an error.
- **Fix:**
  - In `onDashboardClick`, return when `findRepo(path)?.error !== null`.
  - Give error tiles a class with no pointer cursor and no hover style.
  - Add a test that clicks the broken tile.

**2. A failed refresh can wipe the values the tile already shows.**
- **Where:** dashboard.html:1935 (1926-1944).
- **Spec:** "A failed GitHub fetch keeps the last good values beside the error."
- **What goes wrong:** the server keeps the last values only in its in-memory cache. After `jam-factory-server` restarts that cache is empty: `just install-server`, a launchd KeepAlive restart, or the restart README asks for after a config change all do this. On the next refresh with `gh` failing (offline, or expired auth), the server replies `{name:null, version:null, prs:null, error}`. `refreshRepoGithub` then replaces the tile's good values with those nulls.
- **Evidence (probe):** the tile text went from `akka-javasdk akka/sdk v3.4.1 3 PRs …` to `sdk akka/sdk – PRs … gh: network down`.
- **Fix:** when `reply.error !== null`, keep each shown value whose reply field is null (`name: reply.name ?? shown.name`, and so on). Add a test.

**3. The removed Sessions page leaves dead code.**
- **Where:** dashboard.html:1288 (1288-1295) and dashboard.html:5338 (5338-5351).
- **Spec:** "the removed pages must leave no dead code."
- **What is dead:**
  - The `worktree`, `intellij`, `zed`, `iterm` and `lazygit` entries of `CARD_ACTIONS`.
  - The `worktree`, `lazygit` and `openTool` branches of `runAction`.
  - `goToWorktree`.
- **Why they are dead:** the only caller of `runAction` is `onCardAction` on `#session-card`. That element's buttons come from `STRIP_ACTIONS`, which holds only `archive`.
- **Evidence (mutation):** I cut `CARD_ACTIONS` down to `archive`, made `runAction` archive-only and deleted `goToWorktree`. The node suite still passes 451 of 451.
- **Also dead:** `.row .body` at dashboard.html:214 keeps the 3-column grid and the `color: inherit; text-decoration: none` that only the removed anchor rows used. Both remaining row kinds override the grid.
- **Fix:**
  - Define a single `STRIP_ACTIONS = [archive]`.
  - Call `archiveSession` from `onCardAction`.
  - Delete `goToWorktree`.
  - Trim `.row .body`.
  - Update `app/core/dashboard/dashboard.test.cjs:1117`, which reads `CARD_ACTIONS`.

#### Minor (Nice to Have)

4. **One stuck refresh stops all scheduled refreshes.** `nextDueRepo` (dashboard.html:1947) returns null while any repo is refreshing. `SystemRunner` sets no timeout (`prs.rs:110`). If `gh` stalls, for example when the network drops in the middle of a request, that repo stays `refreshing: true` until the page reloads. No repo refreshes again, and that tile's button does nothing. Fix: put a timeout on the fetch (AbortController).

5. **Clock skew can cause endless refreshes.** dashboard.html:1954 compares the server's `fetchedAt` with the client clock. Take a browser in a VM whose clock runs 5 minutes or more ahead of the host. Every repo is due again right after its refresh, so the dashboard refreshes one repo every ~5 s, forever. Fix: age fresh replies by the client's receive time, and use the server time only for the cached seed.

6. **⌘-click opens no new browser tab.** Tiles are `div`s, so ⌘-click or middle-click cannot open a PRs page in a new browser tab. The removed session rows were `<a href>`, so they could. dashboard.test.cjs:4557 even asserts that the page opens in place. Fix: render the tile as `<a href="#/prs/…">` and intercept the click only in the app.

7. **No keyboard path to a tile.** dashboard.html:6408 returns early on the dashboard, and tiles take no focus. The removed Sessions page had ↑, ↓ and Enter.

8. **Docs gaps.**
   - README.md:217 does not say that tiles refresh every 5 minutes while the home page shows.
   - The GLOSSARY.md entry for Home page lists only the alias "main page". The spec and the code (route kind `dashboard`, `renderDashboard`, `#dashboard`) say "dashboard".

### Questions
- **The throttle works per page, not per server.** The app window and a browser tab, which the spec explicitly supports, each run their own scheduler. So two refreshes can overlap, and GitHub gets one pair of calls per open dashboard. Is that intended? A guard on the server would make "at most one at a time" hold across windows: serve the cached reply when it is younger than 5 minutes unless the request is forced, and use a mutex.
- **`View` keeps one variant.** `View` still has a single `Worktree` variant, and `VIEWS` is `[View; 1]`. Is that only to keep the JS `view` parameter stable?

### Declined to judge
- The 6 `server::pty` / `server::terminal` test failures under a full parallel `cargo test`: they fail at base too, pass alone at head, and the diff touches none of those files.
- `{owner}`/`{repo}` come from gh's remote lookup, not from the config's `github` field. `gh pr list` on the PRs page does the same.
- No HTTP-router test for `/api/repos/github`. The prs and github routes have none either.
- No timeout on `gh`. That is the convention in sibling code; only its effect on the whole scheduler is listed, as minor issue 4.
- Old `#/sessions` and `#/terminals` bookmarks now show "session not found". The app stores no hashes, and the spec removes those pages without asking for redirects.
- `forget_on_destroy` is now registered each time a view is created. Views close only with their window, so this still happens once per window.
- `gh` runs synchronously inside the request handler. The server spawns one thread per connection, and the PRs routes work the same way.

### Recommendations
Fix issues 1–3, each with a test: a click on an error tile, a failed refresh after a server restart, and the removal of the dead branches. Issues 4 and 5 are cheap hardening in `refreshRepoGithub`.

### Assessment
**Ready to merge?** With fixes

**Reasoning:** The feature matches the plan and is well tested, and `just check` and the test suites pass. But an error tile still opens the PRs page, a failed refresh after a server restart drops the shown values, and the removed Sessions page leaves dead branches. All three go against explicit spec lines.
