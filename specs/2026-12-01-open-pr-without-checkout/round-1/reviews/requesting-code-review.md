## Review: open a PR without checking it out (79ef798..37cda4b)

I reviewed the whole range in one pass. The change touches 3 files: `app/core/dashboard/dashboard.html`, `app/core/dashboard/dashboard.test.cjs` and `GLOSSARY.md`.

To check behaviour I ran probes against a scratch copy of the dashboard and its test harness, under `/private/tmp/claude-502/-Users-renato-Sources-octonato-jam-factory-open-pr-without-checkout/ccfd73fc-fc2c-4a2d-b627-c9e68aba5820/scratchpad/probe/`. The checkout itself was not modified.

**Test run:** `node --test core/dashboard/dashboard.test.cjs` passes 442/442 at 37cda4b. I did not run `cargo test` or `just check`, because the range changes no Rust file.

### Strengths
- **Spec coverage.** Every intended behaviour is implemented and tested:
  - Enter and Cmd+click on a PR no worktree holds open the PR page, with no POST.
  - `c`, `r`, `e`, `i` and the row icon still check out. A PR a worktree holds keeps the old path.
  - `c` and the check-out button land on the new worktree page with `shell 1` open.
  - On failure the page stays and the error shows.
  - A PR that is no longer open shows "PR #N is not open." and offers no check out.
  - A PR that gains a worktree elsewhere shows that worktree.
  - `o`, `u` and the back keys work.
  - A standalone PR window keeps the new worktree in scope.
- **The `prPageCheckouts` guard** in `prPageHolder` (`app/core/dashboard/dashboard.html:3223`) stops the page's own repos reload from jumping to the GitHub item. I removed the guard as a mutation, and 4 tests failed. The guard is well covered.
- **`showGithubView` now compares the view's `path` key.** Without this, going from one PR page to another, or from a PR page to a worktree GitHub item, would leave the old page in the native view. The test "a PR page after another PR page shows its own PR" covers it.
- **Reuse.** The new code reuses `prBodyHtml`, `prChips`, `prMarker`, `runPrAction` and the `github-item` layout. `withFreshPr` removes duplicated code in `refreshPr`. Output is escaped everywhere, and the route regex rejects bad PR numbers.
- **Tests run the real page code** in the VM harness. `hashRecorder` catches `location.replace` too, so the "no GitHub item jump" test is meaningful.

### Issues

#### Critical (must-fix)
None.

#### Important (should-fix)

**1. In a browser, a PR page whose PR gains a worktree redirects to an empty page.**
- **Where:** `dashboard.html:5812 (5812-5816)` always redirects to `githubHash(holder)`.
- **What goes wrong:** in a browser, `hasGithubItem` is false, so that route has no GitHub item. The page shows the worktree card, a bar with only "▣ Terminal", no current item, and an empty pane.
- **Sibling code:** `opensOnGithub` (`dashboard.html:2551`) checks `hasGithubItem` before it redirects. The new redirect does not.
- **Common trigger:** in a browser, open the PR page, press `c`, then press the browser's Back button.
- **Evidence:**
  - Probe G: hash `#/github/%2Fs%2Fakka%2Fsdk%2Ffix-login`, current bar items `[]`, bar `[▣ Terminal]`.
  - Probe A (a PR that gains a worktree while the browser shows its PR page): same result, and the `github-view` placeholder is `""`.
  - The existing test `app/core/dashboard/dashboard.test.cjs:5597` runs in browser mode and asserts this blank page.
- **Fix:** redirect to `hasGithubItem(holder) ? githubHash(holder) : worktreeHash(holder)`, and add an in-app variant of that test.

**2. The back key from the PR page loses the PRs page filter.**
- **Where:**
  - `render()` clears `prFilter` on any route other than `prs`.
  - `prPageKey` (`dashboard.html:6160`) restores only `selectedItem`.
  - The `pr` branch of `recordPageOrigin` (`dashboard.html:5866`) also records no filter.
- **Before this change:** typing a filter, pressing Enter and then a back key returned to the filtered list. The worktree page's `pageOrigin` restores the filter.
- **Now:**
  - Filter → Enter → PR page → `l` gives an empty filter.
  - Filter → Enter → PR page → `c` → worktree page → `l` also gives an empty filter.
- **Evidence:**
  - Probe B (via the PR page): `filter= "" field= "" selected= 12`.
  - Probe B3 (sibling path through a held PR): `filter= "fix" field= "fix" selected= 12`.
  - Probe C (PR page, then check out, then back): `filter= ""`.
- **Fix:** keep the PRs page filter with the PR page as its origin, the way `pageOrigin` does. Restore it in `prPageKey`, and pass it on in the `pr` branch of `recordPageOrigin`. Extend the test at `dashboard.test.cjs:5644` to set a filter first.

#### Minor (nit)

**3. Cmd+click on the PR page's bar item does nothing.**
- `buildPrPage` (`dashboard.html:3269`) attaches no listener to `#pr-page-bar`.
- The worktree bar attaches `onRowClick`.
- The "Everywhere" row of the shortcuts dialog says "⌘ click: Open a row or bar item in a new window".
- **Fix:** add `$('pr-page-bar').addEventListener('click', onRowClick)`.

**4. Two glossary entries no longer match.**
- `GLOSSARY.md` defines "Bar" as "The row under the worktree card…".
- It defines "GitHub item" as "The bar item that shows the worktree's PR…".
- The PR page now has a bar and a GitHub item with no worktree.
- `AGENTS.md` asks to update an entry when a change shifts the meaning of a term the glossary defines.

### Recommendations
- **Commit message of e26a29d.** It claims that `c` and the check-out button exist, and that Enter opens the PR page. Both arrive in later commits: `c` and the button in 37cda4b, Enter in eba684a. This only matters if the commits are not squashed.

### Declined to judge
- **Go menu keys on the PR page do nothing:** ⌘N, ⌘G, ⌥⌘[ and ⌥⌘]. The spec is silent, and the page has one bar item.
- **Board keys don't reach the page while the native GitHub view has focus.** The worktree GitHub item behaves the same way.
- **The PR page can show "loading…" with no end.** This needs the cache to lack the PR and the fresh `api/prs` fetch to fail. `showWorktreePrs` drops failures the same way on the worktree page. In practice the PRs page fills the cache first.
- **In a standalone PR window, back from the new worktree loops** back to its GitHub item. This is tested and intended, because the PR page is the window's root.
- **`o` is ignored during a running check out.** This comes from `runPrAction`'s `prBusy` check, which the PRs page already had.
- **Two windows can check out the same PR at once,** because `prBusy` is per window. This is a server-side concern and predates the change.
- **I did not run `cargo test` or `just check`,** because the range has no Rust change.

### Assessment
**Ready to merge?** With fixes.

**Reasoning:** The core flow is correct and well tested in the app. Two things should be fixed first:
- the browser redirect to an empty GitHub item page
- the PRs page filter that the back key drops

Each fix is small.
