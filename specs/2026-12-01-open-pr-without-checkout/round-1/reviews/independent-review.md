NEEDS WORK

## Findings

1. **should-fix**: `app/core/dashboard/dashboard.html:6160` (6160-6168) and `dashboard.html:5866`. Going back from the PR page drops the PRs page filter.
   - Enter on a filtered PRs page now opens the PR page. A back key then lands on an unfiltered list. Before this change, Enter opened the worktree page, and back restored the filter through `leavePage` (`dashboard.html:6106`). The existing test "back from a page entered from a PRs page restores its selection and filter" sets that convention.
   - `prPageKey` restores only `selectedItem`. `recordPageOrigin` for a `pr` origin sets no `prFilter`, so PR page, then `c`, then back loses the filter too.
   - Evidence, a probe in a throwaway worktree: `checkoutApp()`, type `fix` in the filter, ArrowDown, Enter, then Escape. Result: hash `#/prs/%2Fs%2Fakka%2Fsdk%2Fmain`, `prFilter` is `""`, and the field is `""`.

2. **should-fix**: `dashboard.html:5814`. In a browser, a PR page whose PR gains a worktree goes to a GitHub item that a browser does not have.
   - `render()` always replaces the hash with `githubHash(holder)`. The sibling `opensOnGithub` (`dashboard.html:2551`) goes to the GitHub item only when `hasGithubItem` holds, which is app-only.
   - Evidence, a probe: `prPageApp()` (browser), push `fixLogin` into the repos, then poll. The hash becomes `#/github/%2Fs%2Fakka%2Fsdk%2Ffix-login`. The bar shows only `Terminal`, no item is current (`currentBarLinks` is `[]`), and `github-view` is empty. The user sees a blank worktree page.
   - `app/core/dashboard/dashboard.test.cjs:5597` runs in browser mode and checks only the page ids, so it accepts this page.

3. **should-fix**: `dashboard.test.cjs:5777`. "a standalone PR window keeps the new worktree in scope after check out" does not test scope.
   - Mutation: make the `pr` branch of `standaloneWorktrees` (`dashboard.html:5895`, 5895-5900) `return []`. All 442 tests still pass.
   - Under that mutation a probe shows `inScope` false for the new worktree and its GitHub item. Going to the GitHub item in the standalone PR window bounces back to `#/worktree/…`.
   - The test passes because `openWorktree` renders, which sets `shownHash` to the worktree hash before the test sends `hashchange`. The out-of-scope restore then writes the same hash. The requirement "a standalone window opened on a PR page keeps working after the check out" therefore has no real evidence.

4. **should-fix**: `dashboard.html:6605`. ⌘= and ⌘- on the PR page in the app change the board font, not the GitHub view.
   - `stepTextSize` zooms the GitHub view only for `home` and `github` routes. The PR page shows the same GitHub view, so the "Everywhere" shortcut "Make the text of the shown tab bigger or smaller" acts on the wrong thing there.
   - Evidence, a probe: `prPageApp(…, async () => {})` (app), then `stepTextSize(1)`. `githubZoom` stays at 1, and `fontSize` goes from 18 to 19.

5. **nit**: `dashboard.html:3243`. When the fresh PR list fails and the cache lacks the PR, the PR page shows `loading…` forever with no error. `showWorktreePrs` drops error replies. The PRs page shows the error in the same case. Probe: fresh reply `{ error: 'gh: not logged in', prs: [] }` leaves the card at `loading…`.

6. **nit**: `dashboard.html:3269`. `buildPrPage` attaches no `onRowClick` to `pr-page-bar`. A ⌘ click on its GitHub bar item does not open a new window, although the "Everywhere" row says ⌘ click opens a bar item in a new window.

## Questions

- `failPrView` drops a late show failure from an earlier PR page by object identity. No test covers that guard: the mutation removing it survives. Is a guard test wanted, as for `failGithubView`?

## Verification

- Target: `79ef7981e421b813dafaae48b1b669888bf7a797..37cda4b` on `octonato/open-pr-without-checkout`. The working tree was clean at `37cda4b`.
- I ran `node --test app/core/dashboard/dashboard.test.cjs` in the checkout: 442 passed, 0 failed.
- I did not run `cargo test` or `just check`. The range changes no Rust file, only `dashboard.html`, `dashboard.test.cjs` and `GLOSSARY.md`.
- Throwaway worktree at `37cda4b`: 4 probes and 13 mutations.
  - Caught: holder ignoring the page check out, no busy guard, `same` ignoring the view path, `inScope` refusing PR pages, `worktreePrs` dropped on PR routes (the suite hangs in a reload loop), no origin from a PR page, a tab opened after leaving the page, refresh skipping `worktreePrs`, `window` ignoring a held PR, the back key not selecting the PR, and `missingPrHtml` always loading.
  - Survived: the `failPrView` identity guard, and `standaloneWorktrees` returning `[]` for a PR root (finding 3).
- The sandbox hid one hung mutation run. I stopped it outside the sandbox, then removed the worktree.
- Test integrity: two existing tests changed: the filter Enter assertion and Cmd+click on a new PR. Both follow the requested behaviour. The other test changes add tests.
- Scope: all three files belong to the task. `AGENTS.md`: `GLOSSARY.md` defines the new term "PR page".
